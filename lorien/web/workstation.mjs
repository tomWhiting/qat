// An agent supplies a sample (paths, marks and a reading), a bounded
// transcript and a command channel. Keep one surface per session id.
function terminal(job, open, pin, changed) {
  const node = document.createElement('div')
  node.className = 'station'
  node.innerHTML = `<button class="visit"><strong></strong><span></span></button>
    <button class="keep"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 4h10m-8 0v6l-3 4h12l-3-4V4m-3 10v7"/></svg></button>
    <div class="reading"></div>
    <div class="scrollback" tabindex="0" data-scroll><div></div></div>
    <label class="prompt"><span aria-hidden="true">›</span><input type="text" autocomplete="off" autocapitalize="none" spellcheck="false" maxlength="128" placeholder="help"></label>`
  const get = (selector) => node.querySelector(selector)
  const visit = get('.visit'),
    keep = get('.keep'),
    output = get('.scrollback'),
    field = get('input')
  const prompt = get('label'), reading = get('.reading')
  visit.id = 'visit-' + job.id
  keep.id = 'keep-' + job.id
  field.id = 'shell-' + job.id
  get('strong').textContent = job.name
  get('.visit span').textContent = job.task
  visit.onclick = open
  keep.onclick = pin
  output.onkeydown = (event) => {
    if (event.key === 'Enter' && !event.repeat && !visit.inert) {
      event.preventDefault()
      open()
    }
  }
  field.ariaLabel = job.name + ' terminal'
  output.ariaLabel = job.name + ' output'
  output.setAttribute('role', 'log')
  output.setAttribute('aria-live', 'off')
  let index = 0, pending = '', follow = true
  const bottom = () => output.scrollHeight - output.scrollTop - output.clientHeight < 3
  output.onscroll = () => {
    if (!output.inert) follow = bottom()
  }
  // Unchanged rows keep their DOM text nodes, including the ends of
  // a live selection. Only the bounded prefix can retire on a new tick.
  function print() {
    const list = output.firstElementChild
    while (list.firstChild && list.firstChild.row !== job.rows[0]) list.firstChild.remove()
    for (let i = list.childElementCount; i < job.rows.length; i++) {
      const line = document.createElement('div')
      line.row = job.rows[i]
      line.textContent = line.row.text
      list.append(line)
    }
  }
  field.onkeydown = (e) => {
    if (e.isComposing) return
    if (e.key === 'Enter') {
      e.preventDefault()
      if (e.repeat || !field.value.trim()) return
      const previous = job.sample
      job.command(field.value)
      field.value = ''
      index = job.history.length
      pending = ''
      follow = true
      print()
      changed(previous)
    } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.preventDefault()
      if (index === job.history.length) pending = field.value
      index = Math.max(0, Math.min(job.history.length, index + (e.key === 'ArrowUp' ? -1 : 1)))
      field.value = job.history[index] ?? pending
      field.setSelectionRange(field.value.length, field.value.length)
    }
  }
  print()
  return {
    node,
    field,
    output,
    visit,
    keep,
    prompt,
    reading,
    print,
    scroll() {
      if (follow && !output.inert && !output.contains(document.getSelection()?.anchorNode)) {
        output.scrollTop = output.scrollHeight
      }
    },
  }
}

// Retiling changes the destination of each surface. The starting coordinates
// remain the original six positions, even after a change of partner.
function tiles(count, main, peer, narrow) {
  const others = Array.from({ length: count }, (_, i) => i).filter((i) => i !== main && i !== peer)
  return Array.from({ length: count }, (_, i) => {
    const k = others.indexOf(i)
    if (k >= 0) return [k / others.length, 0, 1 / others.length, 0, 1, 0]
    if (peer < 0) return [0, 0, 1, 1, 0, 1]
    if (narrow) return i === main ? [0, 0, 1, .64, 0, 1] : [0, .64, 1, .36, 0, 0]
    return i === main ? [0, 0, .54, 1, 0, 1] : [.54, 0, .46, 1, 0, 0]
  }).flat()
}

const colours = [0x80ebd1, 0xffbd77, 0xa8bbff, 0xf998a7, 0xc2a4ff, 0x8fd6f8]
export function workstation(a, jobs) {
  const { mix, clamp } = a
  const views = new Map()
  const narrow = () => a.width < 670
  let primary = 0, kept = -1, peer = -1, small, timer, focus, boxes = []
  const layout = a.travel(tiles(jobs.length, primary, peer, narrow()))
  const busy = () => a.moving || layout.moving
  const moving = () => !a.quiet && a.depth ? 530 : 0
  const prior = jobs.map((j) => j.sample), last = jobs.map(() => -Infinity)
  function tile() {
    small = narrow()
    layout.to(tiles(jobs.length, primary, peer, small), performance.now(), moving())
    a.invalidate()
  }
  function open(i) {
    if (busy()) return
    const previous = primary
    primary = i
    peer = kept === i ? (a.depth && i !== previous ? previous : -1) : kept
    tile()
    const job = jobs[i]
    if (!a.depth) a.enter(job.id, null)
    a.retarget(job.id, 'visit-' + job.id)
    focus = job.id
  }
  function pin(i) {
    if (busy()) return
    kept = kept === i ? -1 : i
    peer = kept === primary ? -1 : kept
    if (a.depth) focus = jobs[primary].id
    tile()
  }
  function update() {
    if (!jobs.some((j) => j.running)) {
      clearTimeout(timer)
      timer = undefined
    }
    a.invalidate()
  }
  function tick() {
    timer = undefined
    const now = performance.now()
    jobs.forEach((job, i) => {
      if (!job.running || now - last[i] < 520) return
      prior[i] = job.sample
      job.tick()
      last[i] = now
      views.get(job.id).print()
    })
    a.invalidate()
  }
  function render(job, i, rect, now) {
    const { x, y, w, h, dock, detail, active } = rect
    const accent = colours[i % colours.length]
    const frame = a.place('region-' + job.id, 'section', null, x + w / 2, y + h / 2, w, 'agent')
    frame.style.height = h + 'px'
    frame.style.setProperty('--agent', '#' + accent.toString(16).padStart(6, '0'))
    frame.style.zIndex = String(Math.round(detail * 10 + active))
    if (!views.has(job.id)) {
      const view = terminal(job, () => open(i), () => pin(i), (previous) => {
        if (previous !== job.sample) {
          prior[i] = previous
          last[i] = performance.now()
        }
        update()
      })
      views.set(job.id, view)
      frame.append(view.node)
    }
    const view = views.get(job.id)
    const { node, visit, keep, reading, field, output, prompt } = view
    const tight = narrow()
    const live = job.running ? 'Running' : job.failed ? 'Failed' : 'Paused'
    const value = job.entries.at(-1) ?? 'Ready'
    const pinned = kept === i
    node.dataset.state = live
    const label = (pinned ? 'Unpin ' : 'Pin ') + job.name
    keep.ariaPressed = String(pinned)
    keep.ariaLabel = 'Keep ' + job.name + ' nearby'
    keep.title = label
    visit.ariaLabel = job.name + ' · ' + job.task + ' · ' + live + ' · Open terminal'
    if (reading.textContent !== value) reading.textContent = value

    const pad = mix(tight ? 3 : 14, 2, dock)
    const shrink = clamp((w - 98) / 18)
    const compact = clamp((h - 38) / 21) * (1 - dock)
    const header = mix(mix(40, 53, detail), 29, dock)
    const graphW = mix(
      Math.max(42, Math.min(w * (tight ? .26 : .4), w - (tight ? 211 : 246))),
      w - 2 * pad - 12,
      dock,
    )
    const graphH = mix(Math.min(h * .57, 92), 22, dock)
    const previewY = mix(h / 2, h - 18, dock)
    const chartH = Math.max(19, Math.min(118, h * .25, h - 156 * active - 90 * (1 - active)))
    const band = mix(graphH, chartH, detail)
    const full = mix(graphW, w - 2 * pad - 22, detail)
    const extent = job.sample?.square ? Math.min(full, band) : full
    const centerX = mix(mix(w - graphW / 2 - pad - 36, w / 2, dock), w / 2, detail)
    const centerY = mix(previewY, header + band / 2, detail)
    const metaTop = mix(mix(h / 2 + 11, h - 4, dock), header + band + 4, detail)
    const bottom = h - 5
    const ruleY = mix(bottom, metaTop + 26, detail)
    // The reference's transcript owns selection and scroll. Its name
    // and drawing are the live target for entering that terminal.
    visit.style.height = (ruleY + 4) + 'px'
    const room = Math.max(0, bottom - ruleY - 5)
    const edit = Math.min(room, 40 * active)
    const style = node.style
    const px = (k, v) => style.setProperty('--' + k, v + 'px')
    px('pad', pad)
    px('visitY', mix(mix(h / 2 - 32, 0, dock), 0, detail))
    px('name', mix(tight ? 16 : 20, tight ? 13 : 16, dock))
    px('pinY', mix(mix(h / 2 - 20, -6, dock), 0, detail))
    px('readY', metaTop)
    px('logY', ruleY + 3)
    px('logH', room - edit)
    px('editH', edit)
    px('pinW', Math.min(40, w * .36) * shrink)
    style.setProperty('--compact', String(compact))
    keep.inert = shrink < .5
    prompt.inert = field.inert = active !== 1 || !a.depth || busy()
    output.inert = detail !== 1 || !a.depth || busy() || room - edit < 17
    visit.inert = detail === 1 && active === 1 && !!a.depth
    const dx = x + centerX, dy = y + centerY
    const t = a.quiet ? 1 : clamp((now - last[i]) / 520)
    const blend = t * t * (3 - 2 * t)
    const current = job.sample
    if (current) {
      const old = prior[i] ?? current
      const project = (
        p,
        q,
      ) => [dx + (mix(p[0], q[0], blend) - .5) * extent, dy + (mix(p[1], q[1], blend) - .5) * band]
      for (const [k, path] of current.paths.entries()) {
        let start = project(old.paths[k][0], path[0])
        for (let j = 1; j < path.length; j++) {
          const next = project(old.paths[k][j], path[j])
          a.line(...start, ...next, k === 0 ? 1.8 : 1.25, accent)
          start = next
        }
      }
      for (const [k, mark] of current.marks.entries()) {
        const p = project(old.marks[k], mark)
        a.dot(...p, 8 - dock * 3, accent)
        a.dot(...p, 3 - dock, 0x0e1b2d)
      }
    }
    a.line(x + pad, y + ruleY, x + w - pad, y + ruleY, 1, a.rule)
  }
  function hit(x, y) {
    const i = boxes.findIndex((b) => x >= b.x && y >= b.y && x <= b.x + b.w && y <= b.y + b.h)
    if (i >= 0 && !(a.depth && primary === i)) open(i)
    return true
  }
  return {
    get travelling() {
      return layout.moving
    },
    hit,
    forward() {
      const i = jobs.findIndex((job) => views.get(job.id).visit === document.activeElement)
      if (i >= 0 || !a.depth) open(i >= 0 ? i : primary)
    },
    pause() {
      clearTimeout(timer)
      timer = undefined
    },
    running() {
      return layout.moving || (!a.quiet && last.some((t) => performance.now() < t + 520))
    },
    draw(now) {
      if (small !== narrow()) tile()
      layout.advance(now, a.quiet)
      const running = jobs.filter((j) => j.running).length
      if (running && timer === undefined) timer = setTimeout(tick, 1800)
      const t = a.steps[0], w = a.width, h = a.height
      const cols = small ? 1 : 2, rows = Math.ceil(jobs.length / cols)
      const home = a.rows(rows)
      const bar = small ? 62 : 80
      const heads = jobs[primary].name
      a.heading(
        'Geometry lab   /   Local sessions',
        'Agent workstation',
        running + ' running' + (kept < 0 ? '' : '   ·   ' + jobs[kept].name + ' pinned'),
        a.depth ? 'All agents ↩' : 'Open ' + heads + ' →',
        a.depth ? a.back : () => open(primary),
        running ? 'Pause all' : 'Resume all',
        () => {
          for (const j of jobs) j.running = !running
          update()
        },
      )
      boxes = jobs.map((_, i) => {
        const [x, y, r, b, dock, active] = layout.values.slice(i * 6, i * 6 + 6)
        const gap = small ? 0 : 18
        // Fold the short descriptions into their own headers before
        // the names cross rows. Open the log only as its rule clears.
        const ease = (v) => v * v * (3 - 2 * v)
        const fold = ease(clamp(t / .32))
        const travel = ease(clamp((t - .24) / .52))
        const across = mix(travel, ease(clamp(t / .5)), dock)
        const down = mix(travel, ease(clamp((t - .18) / .53)), dock)
        const arrive = ease(clamp((t - .71) / .29))
        return {
          x: mix((i % cols) * w / cols + gap / 2, x * w + gap / 2, across),
          y: mix(
            home[Math.floor(i / cols)] - h / (2 * rows),
            dock * (h - bar) + y * (h - bar),
            down,
          ),
          w: mix(w / cols - gap, w * r - gap, mix(travel, fold, dock)),
          h: mix(h / rows, (1 - dock) * b * (h - bar) + dock * bar, mix(travel, fold, dock)),
          dock: fold * dock,
          detail: arrive * (1 - dock),
          active: arrive * active,
        }
      })
      jobs.forEach((job, i) => render(job, i, boxes[i], now))
      if (!a.depth) focus = null
      if (!busy()) {
        for (const view of views.values()) view.scroll()
        if (focus) {
          views.get(focus).field.focus({ preventScroll: true })
          focus = null
        }
      }
    },
  }
}
