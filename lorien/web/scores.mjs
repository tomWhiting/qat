// The host keeps the travel clock and the marks. Scores keep the subjects.
const nearest = (rows, y) =>
  rows.reduce((k, v, i) => Math.abs(y - v) < Math.abs(y - rows[k]) ? i : k, 0)
const colour = (c) => '#' + c.toString(16).padStart(6, '0')
const tau = 2 * Math.PI
// A label is attached to the same sampled mark as its leader. Travel
// first, then open the letters along the moving tip. No opacity channel.
function branch(a, from, to, f) {
  const g = a.clamp(f * 1.27)
  const x = a.mix(from[0], to[0], g), y = a.mix(from[1], to[1], g)
  const size = a.clamp((f - .1) / .9)
  const length = Math.hypot(x - from[0], y - from[1]) || 1
  const stop = Math.max(0, 1 - 14 * size / length) * a.clamp((1 - f) * 3)
  if (f > 0 && f < 1) {
    a.line(
      ...from,
      a.mix(from[0], x, stop),
      a.mix(from[1], y, stop),
      Math.sin(Math.PI * f) * 1.5,
      0x77a4bc,
    )
  }
  return [x, y, size]
}

function tint(from, to, t) {
  const at = (shift) => {
    const x = (from >> shift) & 255
    return Math.round(x + (((to >> shift) & 255) - x) * t) << shift
  }
  return at(16) | at(8) | at(0)
}

function plot(a) {
  const { line, dot, mix, clamp, steps, rows, button, caption, place, enter, back, invalidate } = a
  const days = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']
  const names = ['North lake', 'Quarry', 'Pines']
  // Three equal capacities. Editing the parent redistributes the delta
  // across the stores that still have room. Never infer children on return.
  const stores = [38, 54, 47, 78, 61, 88, 69].map((v, i) => [v - 12 + i, v + 8, v + 4 - i])
  const total = (i) => stores[i].reduce((x, y) => x + y, 0) / 3
  let handles = [], selected = 3, unit
  const open = (i) => {
    selected = i
    if (!a.depth) enter('week', 'cell-' + i)
    else if (a.depth === 1) enter(days[i], 'store-0')
  }
  const change = (i, v) => {
    const water = stores[i]
    let delta = 3 * clamp(Math.round(v), 0, 100) - Math.round(total(i) * 3)
    for (let j = 0; delta; j = (j + 1) % 3) {
      const amt = Math.sign(delta)
      if (water[j] + amt >= 0 && water[j] + amt <= 100) {
        water[j] += amt
        delta -= amt
      }
    }
    selected = i
    invalidate()
  }
  function field(id, label, value, x, y, f, update) {
    const cell = place(id, 'input', label, x + 10 * f, y, 63, 'value', f)
    cell.type = 'number'
    cell.min = 0
    cell.max = 100
    cell.step = 'any'
    cell.inert = f < 1 || !a.depth
    if (document.activeElement !== cell) cell.value = value
    cell.oninput = () => {
      if (cell.validity.valid && cell.value !== '') update(cell.valueAsNumber)
    }
    cell.onchange = cell.onblur = () => {
      if (!cell.validity.valid || cell.value === '') cell.value = value
      invalidate()
    }
    cell.onkeydown = (e) => {
      if (e.key === 'Enter') {
        cell.blur()
        back()
      }
    }
    return cell
  }
  return {
    forward() {
      if (a.depth < 2) open(selected)
    },
    hit(x, y) {
      if (!a.depth) open(nearest(handles.map((h) => h[0]), x))
      else if (a.depth === 1) open(nearest(handles.map((h) => h[1]), y))
      return true
    },
    start(id, _x, y) {
      if (a.depth || !id.startsWith('day-')) return
      const i = Number(id.split('-').at(-1)),
        was = stores[i].slice(),
        prior = selected,
        start = total(i)
      let moved = false
      return {
        move(_, v) {
          if (Math.abs(v - y) > 3) moved = true
          if (moved) {
            stores[i] = was.slice()
            change(i, start + (y - v) / unit)
          }
        },
        end() {
          if (!moved) open(i)
        },
        cancel() {
          stores[i] = was
          selected = prior
        },
      }
    },
    draw() {
      const { width: w, height: h, depth: d, ink } = a, [t, u] = steps
      const margin = w < 500 ? 23 : 54, ys = rows(7, 8, h - 16), basins = rows(3, 14, h - 28)
      unit = (h - 102) / 100
      const bottom = h - 51, values = stores.map((_, i) => total(i))
      const avg = values.reduce((x, v) => x + v, 0) / 7
      a.heading(
        'Water storage   /   Week 24',
        ['Weekly levels', 'Daily levels', days[selected] + '  /  Reservoirs'][d],
        d === 2
          ? 'Combined ' + Number(total(selected).toFixed(1)) + '%'
          : 'Mean ' + avg.toFixed(1) + '%',
        ['Edit as rows →', 'Explore ' + days[selected] + ' →', 'Return to week ↩'][d],
        d === 2 ? back : () => open(selected),
      )
      const left = Math.max(60, w * .13), right = w * .91
      const span = right - left - 74
      const smooth = (x) => x * x * (3 - 2 * x)
      const phase = (from, to) => smooth(clamp((u - from) / (to - from)))
      const gather = phase(0, .34), separate = phase(.31, .5)
      const seam = phase(.5, .59), fan = phase(.59, .84), roll = phase(.68, 1)
      const origin = mix(left, w * .155, fan)
      const base = mix(ys[selected], h / 2, gather)
      // Turn the coordinate frame. The day axis goes right → down, and
      // the scale goes up → right. The axes stay independent throughout.
      const rails = values.map((value, i) => {
        const x = mix(mix(margin + i * (w - margin * 2) / 6, left, t), origin, gather)
        const y = mix(mix(bottom, ys[i], t), h / 2, gather)
        const at = (s) => [x + t * span * s, y - (1 - t) * unit * 100 * s]
        const level = mix(value, values[selected], gather) / 100
        return { at, level }
      })
      handles = rails.map(({ at, level }) => at(level))
      let previous
      for (let i = 0; i < 7; i++) {
        const { at, level } = rails[i]
        const [x, y] = handles[i], [foot, axis] = at(0)
        const v = Number(values[i].toFixed(1)), chosen = i === selected
        const size = chosen ? 1 : 1 - gather
        const tuck = chosen ? phase(.25, .51) : gather

        // The profile unthreads from the measurements and becomes the
        // spine joining the days. Both ends stay on their own scales.
        const joint = at(level * (1 - smooth(t)))
        if (previous && size) line(...previous, ...joint, mix(2.8, 1.3, t), ink[0])
        if (size) previous = joint
        if (size && (!chosen || u === 0)) {
          line(foot, axis, x, y, mix(1.4, 3, t), 0x447c83)
          line(x, y, ...at(1), 1)
        }
        const anchor = at(level * (1 - gather))
        if (!chosen) {
          dot(...anchor, 12 * size, ink[0])
          dot(...anchor, 6 * size, 0x0f2032)
        }
        const tag = button(
          'day-' + i,
          days[i],
          foot - 30 * t * (1 - tuck),
          axis + 26 * (1 - t) - (chosen ? 43 * tuck : 0),
          44,
          () => d === 2 ? back() : open(i),
          'mid',
          size,
        )
        tag.ariaLabel = days[i] + ' ' + v + '%, ' +
          (d === 0 ? 'edit' : d === 1 ? 'explore reservoirs' : 'return to week')
        tag.inert = size < 1
        const hot = button('day-mark-' + i, '', x, y, 38, () => open(i), '', size)
        hot.ariaLabel = days[i] + ' ' + v + '%, drag vertically or edit'
        hot.inert = !!d
        // Both labels travel at the ends of their own guide. The
        // percentage never has to cross its dot or another day’s line.
        const [px, py] = at(1)
        const vx = mix(px + mix(-18, 43, t), chosen ? foot - 18 : px, gather)
        const vy = mix(py - 26 * (1 - t), axis + (chosen ? 42 : 0), gather)
        const cell = field(
          'cell-' + i,
          days[i] + ' percent',
          v,
          vx,
          vy,
          size,
          (val) => change(i, val),
        )
        cell.inert = t !== 1 || u > 0
        cell.onfocus = () => {
          selected = i
          invalidate()
        }
        cell.style.borderBottomColor = 'transparent'
        caption('amount-' + i, '%', vx + 29 * size, vy, 16, 'value', size)
      }
      if (u > 0) {
        // Each equal-capacity lake owns part of the water AND part of the
        // headroom. Pair those pieces along the selected day before curling.
        let water = 0, empty = values[selected] / 100
        const radius = Math.min(h * .126, w * .135, 74)
        for (let i = 0; i < 3; i++) {
          const amount = stores[selected][i], share = amount / 100, c = ink[i]
          const offset = i / 3
          const start = mix(water, offset, separate)
          const rest = mix(empty, offset + share / 3, separate)
          const x0 = origin + start * span, xr = origin + rest * span
          water += share / 3
          empty += (1 - share) / 3
          const cy = mix(base, basins[i], fan)
          // Reserve the leading eighth for the two straight runs. Bend
          // the rest by turning the tangent, maintaining a uniform scale
          // around the arc. Its centre point finishes at three o'clock.
          const run = span / 3, stem = run / 8
          const joint = mix(x0 + stem / 2, w * .36, fan)
          const cx = mix(x0 + (run + stem) / 2, w * .70, fan)
          // Open symmetrically to a semicircle, then keep the left
          // end at nine o’clock. Centre the actual arc within its row.
          const sweep = tau * roll, startAngle = Math.min(sweep / 2, Math.PI / 2)
          const low = Math.cos(Math.min(Math.PI, sweep - startAngle))
          const length = mix(run - stem, tau * radius, roll)
          const available = basins[1] - basins[0] - 8
          const r = sweep ? Math.min(length / sweep, available / (1 - low)) : 0
          const bend = (s, dry) => {
            if (!fan) {
              const x = dry ? xr + (s - share) * run : x0 + s * run
              return [mix(x, x0 + stem + s * (run - stem), seam), cy]
            }
            if (!roll) return [cx + (s - .5) * length, cy]
            const theta = s * sweep - startAngle
            return [
              cx + r * Math.sin(theta),
              cy + r * ((1 + low) / 2 - Math.cos(theta)),
            ]
          }
          const elbow = mix(x0, joint, seam)
          const shade = tint(0x447c83, c, separate)
          if (seam > 0) {
            line(mix(x0, origin, seam), base, elbow, cy, 2, shade)
            line(elbow, cy, ...bend(0, false), 2, shade)
          }
          if (share < 1) {
            a.path(
              1 + Math.ceil(78 * roll * (1 - share)),
              (s) => bend(share + s * (1 - share), true),
              1 + 2 * roll,
              a.rule,
            )
          }
          if (share > 0) {
            a.path(
              1 + Math.ceil(78 * roll * share),
              (s) => bend(s * share, false),
              3,
              shade,
            )
          }
          dot(...bend(share, false), 8 * separate, c)
          const [lx, ly, f] = branch(a, [elbow, cy], [elbow + w * .042, cy - 20], fan)
          const name = button(
            'basin-' + i,
            names[i],
            lx,
            ly,
            94,
            () => document.getElementById('store-' + i).focus(),
            'mid',
            f,
          )
          name.style.color = colour(c)
          const cell = field(
            'store-' + i,
            names[i] + ' percent',
            amount,
            cx - 8 * roll,
            cy,
            roll,
            (val) => {
              stores[selected][i] = Math.round(val)
              invalidate()
            },
          )
          cell.style.borderBottomColor = 'transparent'
          cell.style.color = colour(c)
          caption('unit-' + i, '%', cx + 20 * roll, cy, 14, 'dim', roll)
        }
      }
      const parent = rails[selected]
      const pivot = parent.at(parent.level * (1 - gather))
      dot(...pivot, 12 + 5 * gather, ink[0])
      dot(...pivot, 6 + 3 * gather, 0x0f2032)
    },
  }
}

function history(a) {
  const { line, dot, button, caption, rows, steps, mix, place, enter, back } = a
  const editions = [
    ['16', 'Wait for the tide to turn.', 'Which part of the tide can we trust?'],
    ['17', 'Cross at the first falling tide.', 'Can we give the crew a sign they can see?'],
    ['18', 'Cross when the lower rocks show.', 'The lower rocks are visible from both banks.'],
  ]
  const drafts = editions.map(() => ({ text: '', range: [0, 0, 'none'] }))
  const observed = [0, 1, 2]
  const emphasis = observed.map((index) => a.travel([0, 1, 2].map((i) => Number(index === i))))
  let latest = 1, chosen = 1
  const arrival = a.travel([0])
  const open = (i) => {
    chosen = i
    enter(editions[i][0])
  }
  const forward = () => {
    if (a.depth === 0) enter('history')
    else if (a.depth === 1) open(chosen)
    else if (a.depth === 2) enter('shore-' + editions[chosen][0], 'sighting-' + observed[chosen])
  }
  const publish = () => {
    latest = 2
    arrival.to([1], performance.now(), a.quiet ? 0 : 440)
    a.invalidate()
  }
  return {
    forward,
    hit(_, y) {
      if (a.depth === 1) open(nearest(rows(latest + 1), y))
      else if (a.depth === 0 || a.depth === 2) forward()
      return true
    },
    start(id, x) {
      if (id !== 'margin' || a.depth > 1) return
      const before = a.depth
      return {
        move(u) {
          a.preview(before + (u - x) / (a.width * .48))
        },
        end(u) {
          a.settle(Math.abs(u - x) < 5 ? 1 - before : Number(steps[0] > .45), 'history')
        },
        cancel() {
          a.settle(before, 'history')
        },
      }
    },
    running: () => arrival.moving || emphasis[chosen].moving,
    draw(now) {
      arrival.advance(now, a.quiet)
      emphasis[chosen].advance(now, a.quiet)
      const more = arrival.values[0]
      const { width: w, height: h, depth: d, ink } = a, [t, u, v] = steps
      const pinned = editions[chosen][0]
      a.heading(
        'Crossing the inlet   /   Sample document',
        d === 3
          ? 'Shore survey  /  ' + pinned
          : d === 0
          ? 'Field notes'
          : d === 1
          ? 'Revision history'
          : 'Revision ' + pinned,
        d === 3
          ? 'Choose a landmark'
          : d === 0
          ? 'Revision ' + pinned
          : d === 1
          ? 'Choose a sentence'
          : 'Draft on ' + pinned +
            (latest > chosen ? ' · ' + editions[latest][0] + ' available' : ''),
        d === 0
          ? 'Pull the margin →'
          : d === 1
          ? 'Read discussion →'
          : d === 2
          ? 'Enter survey →'
          : 'Back to reply ↩',
        d === 3 ? back : forward,
        latest === 1 ? 'Release 18' : null,
        publish,
      )
      const original = rows(2), updated = rows(3)
      const ys = updated.map((y, i) => mix(original[Math.min(i, 1)], y, more))
      const x0 = Math.max(23, (w - 600) / 2), x1 = Math.min(115, w * .21)
      const x = mix(mix(mix(x0, x1, t), x0, u), w * .075, v), len = Math.min(550, w - x - 32)
      const mid = h / 2
      const position = (i) =>
        mix(mix(mid, ys[i], t), i === chosen ? h * .17 : i < chosen ? 12 : h - 12, u)
      const endY = (i) =>
        mix(i === 2 ? mix(position(1), position(i), more) : position(i), h * (.24 + i * .24), v)
      const y = endY(chosen)
      const first = mix(mid - 92, endY(0), t), last = mix(mid + 92, endY(latest), t)
      const r = mix(y, h * .71, u)
      const along = (.43 - .17) / (.71 - .17)
      const q = mix(mix(y, r, along), h * .43, v)
      const reach = len * .89
      line(x, first, x, last, 2, 0x5d97a6)
      for (let i = 0; i <= latest; i++) {
        const [rev, sentence] = editions[i], cy = endY(i), c = ink[i]
        const arrived = i === 2 ? more : 1
        const size = i === chosen ? 1 - v : t * (1 - u) * arrived
        // Open the two halves of the margin as reading lines. The
        // selected one turns again to carry the question and reply.
        const tip = x + reach * t * (1 - u) * arrived
        const far = i === 0 ? first : last
        const height = i === chosen ? (v ? q : r) + (far - cy) * (1 - t) : mix(far, cy, t * (1 - u))
        line(x, cy, tip, height, 1.4, tint(a.rule, c, u * Number(i === chosen)))
        dot(x, cy, 10 * arrived, c)
        const [lx, ly, f] = branch(a, [x, cy], [x + 16 + len * .5, cy - 24 * t * (1 - u)], size)
        const label = button(
          'rev-' + rev,
          sentence,
          lx,
          ly,
          len,
          () => d === 1 ? open(i) : forward(),
          'prose',
          f,
        )
        label.style.textAlign = 'left'
        label.style.color = colour(c)
        label.inert = d !== 1 || f !== 1
        label.ariaLabel = 'Revision ' + rev + ' · ' + sentence
        button(
          'number-' + rev,
          rev,
          mix(x, x / 2, t * (1 - u)),
          cy,
          38,
          () => open(i),
          'mono',
          t * (1 - u) * arrived,
        ).inert = d !== 1
      }
      const body = ['The channel narrows beyond the bend.', 'Keep the beacon on your left.']
      for (let i = 0; i < 2; i++) {
        const [bx, by, f] = branch(a, [x, i ? last : first], [
          x + 16 + len / 2,
          mid + (i ? 65 : -65),
        ], 1 - t)
        caption(i ? 'after' : 'before', body[i], bx, by, len, 'prose', f)
      }
      const grip = button(
        'margin',
        '',
        x,
        (first + last) / 2,
        42,
        () => d ? back() : forward(),
        '',
        1 - u,
      )
      grip.style.height = (last - first + 28) + 'px'
      grip.style.cursor = 'ew-resize'
      grip.ariaLabel = 'Pull margin to compare revisions'
      grip.inert = u > 0
      if (u > 0) {
        const rx = x + reach * (1 - u), qx = mix(x, rx, along)
        dot(qx, q, 8 * u, ink[chosen])
        dot(rx, r, 8 * u, ink[chosen])
        const f = u * (1 - v)
        const [tx, qy, z] = branch(a, [qx, q], [x + 16 + len / 2, q], f)
        const question = button('question', editions[chosen][2], tx, qy, len, forward, '', z)
        question.style.textAlign = 'left'
        question.inert = f !== 1
        const saved = drafts[chosen]
        const [nx, ny, k] = branch(a, [rx, r], [x + 16 + len / 2, r], f)
        const note = place(
          'draft-' + pinned,
          'textarea',
          'Draft on revision ' + pinned,
          nx,
          ny,
          len,
          '',
          k,
        )
        if (!note.placeholder) {
          note.placeholder = 'Write a private reply…'
          note.value = saved.text
          note.maxLength = 4096
          note.setSelectionRange(...saved.range)
        }
        const remember = () => {
          saved.text = note.value
          saved.range = [note.selectionStart, note.selectionEnd, note.selectionDirection]
        }
        note.oninput =
          note.onselect =
          note.onblur =
          note.onkeyup =
            remember
        note.inert = f !== 1
        if (v > 0) {
          // The two discussion anchors separate into the banks. Each
          // observation travels down one of them, in document order.
          const c = ink[chosen], spread = w * .85 * v
          const coast = (i, s) => {
            const bend = .073 * Math.sin(7 * s - .2) + .034 * Math.sin(16 * s + i)
            const from = mix(i ? r : q, (q + r) / 2, s)
            return [x + s * spread, mix(from, h * ((i ? .665 : .255) + bend), v)]
          }
          for (let i = 0; i < 2; i++) {
            a.path(110, (s) => coast(i, s), mix(1.4, 2.2, v), tint(c, ink[i ? 3 : 0], v))
          }
          const tide = [['Bend', 'Flood current still running'], [
            'Beacon',
            'First slack water at the post',
          ], ['Rocks', 'Lower shelf visible from both banks']]
          for (let i = 0; i < 3; i++) {
            const [px, py] = coast(i % 2, .15 + .355 * i)
            const picked = observed[chosen] === i
            const weight = emphasis[chosen].values[i]
            line(x, q, px, py, 1.2 * v, a.rule)
            line(x, q, mix(x, px, weight), mix(q, py, weight), 1.5 * v * weight, c)
            dot(px, py, (10 + 7 * weight) * v, c)
            dot(px, py, 6 * v, 0x101f32)
            const [tx, ty, s] = branch(a, [px, py], [px, py + (i % 2 ? 43 : -31)], v)
            const b = button(
              'sighting-' + i,
              tide[i][0],
              tx,
              ty,
              85,
              () => {
                observed[chosen] = i
                emphasis[chosen].to(
                  [0, 1, 2].map((n) => Number(n === i)),
                  performance.now(),
                  a.quiet ? 0 : 360,
                )
                a.invalidate()
              },
              'mid',
              s,
            )
            b.style.color = colour(picked ? c : ink[3])
            b.ariaPressed = picked
          }
          const [tx, ty, s] = branch(a, [x, r], [w / 2, h * .923], v)
          caption('report', tide[observed[chosen]][1], tx, ty, w - 14, 'mid', s)
        }
      }
    },
  }
}

function pulse(a) {
  const { steps, ink, button, caption, line, dot, rows, mix, enter, back, invalidate } = a
  const samples = [], limit = 36
  const ops = ['Build strokes', 'Submit paint', 'Outside callback']
  const deps = [
    'Travel + row layout → stroke buffer',
    'Stroke buffer → canvas or GPU queue',
    'Browser scheduling → next callback',
  ]
  let last, serial = 0, held = false, frame, operation = 0, positions = [], displayed = [], highest
  const peak = () => samples.reduce((p, s) => p.ms >= s.ms ? p : s)
  const toggle = () => {
    held = !held
    last = null
    invalidate()
  }
  function choose(s) {
    // A pending interval must not move the picture after a keyboard pickup.
    if (displayed.length) samples.splice(0, samples.length, ...displayed)
    frame = s
    held = true
    last = null
    enter(s.id)
  }
  function forward() {
    if (!samples.length) return
    if (!a.depth) enter('frames')
    else if (a.depth === 1 && highest) choose(highest)
    else if (a.depth === 2) enter(operation = frame.spans.indexOf(Math.max(...frame.spans)))
  }
  const ms = (n) => n === 0 ? '~0 ms' : n.toFixed(2) + ' ms'
  return {
    forward,
    running: () => !held && a.depth < 2,
    pause() {
      last = null
    },
    sample(start, layout, paint) {
      if (held || a.depth >= 2 || a.moving) {
        last = null
        return
      }
      if (last && start > last.start) {
        const dt = start - last.start
        if (samples.length === limit) samples.shift()
        samples.push({
          id: ++serial,
          ms: dt,
          spans: [last.layout, last.paint, Math.max(0, dt - last.layout - last.paint)],
        })
      }
      last = { start, layout, paint }
    },
    start(id, x) {
      if (a.depth !== 1 || !highest) return
      const picked = id === 'peak' ? highest : displayed[nearest(positions, x)]
      const previous = held
      held = true
      last = null
      samples.splice(0, samples.length, ...displayed)
      return {
        move() {},
        end() {
          choose(picked)
        },
        cancel() {
          held = previous
        },
      }
    },
    hit(x, y) {
      if (a.depth === 1 && displayed.length) choose(displayed[nearest(positions, x)])
      else if (a.depth === 2) enter(operation = nearest(rows(3, 30, a.height - 60), y))
      else forward()
      return true
    },
    draw(now) {
      const { width: w, height: h, depth: d } = a, [t, u, v] = steps
      const pad = w < 500 ? 16 : 45, width = w - 2 * pad
      const slow = samples.length ? peak() : null
      highest = slow
      displayed = samples.slice()
      const shown = frame ?? slow
      const titles = ['Frame pulse', 'Recent frames', 'Frame ' + shown?.id, ops[operation]]
      a.heading(
        'Lorien   /   This view',
        titles[d],
        d === 3
          ? deps[operation]
          : d === 2
          ? ms(shown.ms) + ' interval'
          : slow
          ? 'Peak ' + ms(slow.ms)
          : 'Sampling…',
        ['See frames →', 'Inspect peak →', 'Trace longest →', 'Back to frame ↩'][d],
        d === 3 ? back : forward,
        d < 2 ? held ? 'Resume' : 'Hold' : null,
        toggle,
      )
      const ys = rows(3, 30, h - 60), mid = h * .5
      const max = slow ? Math.max(20, slow.ms * 1.1) : 20
      positions = samples.map((_, i) => pad + width * (limit - samples.length + i + 1) / limit)
      const part = limit / 3
      const ends = [0, 0, 0, 1]
      if (shown) {
        ends[1] = shown.spans[0] / shown.ms
        ends[2] = ends[1] + shown.spans[1] / shown.ms
      }
      // Follow the selected frame into the waterfall. Each original
      // third remains intact until the cut, including the two seams.
      const selectedIndex = Math.max(0, samples.indexOf(shown))
      const subject = positions[selectedIndex] ?? pad
      const pull = u * (1 - u) * 2
      const coords = (i, k) => {
        const s = samples[i - 1 - limit + samples.length], frac = i / limit
        const at = s ? s.ms : 0
        const b = a.quiet || held ? 0 : Math.sin(now * .004 + frac * 12) * .045
        const py = mid - h * (b + .23 * Math.min(at / max, 1)) * Math.sin(frac * Math.PI)
        const gy = h * .84 - h * .68 * at / max
        const offset = (i - k * part) / part
        const start = mix(ends[k], 0, v), end = mix(ends[k + 1], 1, v)
        const px = mix(pad + width * frac, subject, pull)
        return [mix(px, pad + width * mix(start, end, offset), u), mix(mix(py, gy, t), ys[k], u)]
      }
      for (let k = 0; k < 3; k++) {
        const c = ink[k], y = ys[k]
        line(pad, mix(mid, y, u), pad + width, mix(mid, y, u), 1)
        const base = coords(k * part, k), end = coords((k + 1) * part, k)
        for (let i = k * part; i < (k + 1) * part; i++) {
          line(...coords(i, k), ...coords(i + 1, k), 2.2 + u * 4, c)
        }
        dot(...end, 6 + (k === operation ? 6 * v : 0), c)
        if (u > 0) {
          const pick = () => {
            operation = k
            if (a.depth === 2) enter(k)
            else {
              a.retarget(k)
              invalidate()
            }
          }
          const [lx, ly, l] = branch(a, base, [pad + 75, y - 26], u)
          const b = button('op-' + k, ops[k], lx, ly, 150, pick, '', l)
          b.style.textAlign = 'left'
          b.style.color = colour(c)
          b.inert = u < 1
          const [dx, dy, f] = branch(a, end, [w - pad - 42, y - 25], u)
          caption('duration-' + k, ms(shown.spans[k]), dx, dy, 84, 'mid mono', f)
          if (v > 0) {
            const relation = k === operation
              ? 'Selected'
              : k < operation
              ? 'Upstream'
              : 'Downstream'
            const [sx, sy, s] = branch(a, coords(k * part + part / 2, k), [w / 2, y + 24], v)
            caption(
              'share-' + k,
              relation + '  ·  ' + (ends[k + 1] * 100 - ends[k] * 100).toFixed(1) + '% of interval',
              sx,
              sy,
              width,
              'mid dim',
              s,
            )
            if (k < 2) {
              // Fold the trailing interval of this ruler down to the
              // following row, keeping the free end on its next ruler.
              const [x, y] = base
              const next = coords((k + 1) * part, k + 1)
              line(
                x,
                y,
                mix(pad + width, next[0], v),
                mix(y, next[1], v),
                1,
                tint(a.rule, 0x445a73, v),
              )
            }
          }
        }
      }
      if (slow) {
        const index = limit - samples.length + samples.indexOf(slow) + 1
        const p = coords(index, Math.floor((index - 1) / part))
        const progress = t * (1 - u)
        dot(...p, 11 * progress, ink[1])
        // The peak moves with the live feed. Keep its action in one place
        // and attach the changing reading to it, including on the way back.
        const [x, y, f] = branch(a, p, [w / 2, h * .09], progress)
        const tip = mix(p[1], y + 16, f)
        line(...p, p[0], tip, f, 0x8b765d)
        line(p[0], tip, x, tip, f, 0x8b765d)
        const pick = button('peak', 'Peak · ' + slow.id, x, y, 112, () => choose(slow), 'mid', f)
        pick.inert = progress !== 1
        const [ox, oy, of] = branch(a, coords(0, 0), [pad + 30, h * .92], progress)
        caption('oldest', 'Earlier', ox, oy, 60, 'dim', of)
        const [rx, ry, rf] = branch(a, coords(limit, 2), [w - pad - 24, h * .92], progress)
        caption('latest', 'Latest', rx, ry, 50, 'dim', rf).dataset.last = samples.at(-1).id
      }
    },
  }
}

function mixer(a) {
  const { steps, rows, path, button, clamp, mix, caption, enter, back, invalidate, ink } = a
  const voices = ['Bass', 'Reed', 'Bell'],
    names = [['C₂', 'G₂', 'A₂'], ['E₃', 'D₃', 'C₃'], ['G₄', 'B₄', 'E₄']]
  const freq = [[65.41, 98, 110], [164.81, 146.83, 130.81], [392, 493.88, 329.63]]
  const gains = [[85, 21, 9], [58, 50, 24], [53, 12, 46]].map((v) => names.map(() => v.slice()))
  const harmonics = ['Fundamental', 'Second', 'Third']
  let voice = 0, note = 0, active = 0, ctx, playing = false, start = 0, warning = '', nodes = []
  function gain(k, v) {
    const g = gains[voice][note]
    g[k] = clamp(Math.round(v), 0, 100)
    if (nodes.length) {
      nodes[voice][note][k].gain.setTargetAtTime(g[k] * .0008, ctx.currentTime, .018)
    }
    invalidate()
  }
  function pause() {
    playing = false
    if (ctx) ctx.suspend().catch(() => {})
    invalidate()
  }
  function play() {
    if (playing) {
      pause()
      return
    }
    try {
      if (!ctx) {
        ctx = new AudioContext()
        start = ctx.currentTime
        nodes = gains.map((v, i) =>
          v.map((n, j) => {
            const gate = ctx.createGain()
            const loop = ctx.createBuffer(1, 3 * ctx.sampleRate, ctx.sampleRate)
            const samples = loop.getChannelData(0)
            for (let r = 0; r < samples.length / 3; r++) {
              const t = r / ctx.sampleRate
              samples[j * ctx.sampleRate + r] = Math.min(1, t * 70, (1 - t) * 12) *
                Math.exp(-t * (1 + i))
            }
            const envelope = ctx.createBufferSource()
            envelope.buffer = loop
            envelope.loop = true
            gate.gain.value = 0
            envelope.connect(gate.gain)
            gate.connect(ctx.destination)
            envelope.start(start)
            return n.map((level, k) => {
              const osc = ctx.createOscillator(), vol = ctx.createGain()
              osc.frequency.value = freq[i][j] * (k + 1)
              vol.gain.value = level * .0008
              osc.connect(vol).connect(gate)
              osc.start(start)
              return vol
            })
          })
        )
      }
      playing = true
      warning = ''
      ctx.resume().catch(() => {
        warning = 'Audio unavailable'
        pause()
      })
    } catch {
      warning = 'Audio unavailable'
      playing = false
    }
    invalidate()
  }
  function choose(i) {
    if (a.depth === 0) enter('trio')
    else if (a.depth === 1) {
      voice = i
      enter(voices[i])
    } else if (a.depth === 2) {
      note = i
      enter(names[voice][i])
    }
  }
  function forward() {
    choose([0, voice, note][a.depth])
  }
  const bands = () => rows(3, 44, a.height - 54)
  return {
    pause,
    forward,
    running: () => playing && !a.quiet,
    hit(_, y) {
      choose(nearest(bands(), y))
      return true
    },
    start(id, x, y) {
      if (a.depth !== 3) return
      if (id.startsWith('track-') || id.startsWith('note-')) return
      const k = id.startsWith('partial-') ? Number(id.at(-1)) : nearest(bands(), y)
      const old = gains[voice][note][k]
      const edit = (u) => gain(k, (u - 20) / (a.width - 40) * 100)
      edit(x)
      return { move: edit, cancel: () => gain(k, old) }
    },
    draw() {
      const { width: w, height: h, depth: d } = a, [t, u, v] = steps
      const ys = bands(), cy = h / 2
      const titles = [
        'Three voices',
        'Instruments',
        'Notes',
        'Harmonics',
      ]
      a.heading(
        'Sound   /   Three seconds',
        titles[d],
        warning || ['Original mix', 'Choose a voice', 'Choose a note', 'Drag across a partial'][d],
        [
          'Separate voices →',
          'Inspect ' + voices[voice] + ' →',
          'Shape ' + names[voice][note] + ' →',
          'Return to notes ↩',
        ][d],
        d === 3 ? back : forward,
        playing ? 'Pause' : 'Play',
        play,
      )
      active = ctx ? ((ctx.currentTime - start) % 3) / 3 : 0
      const left = 20, width = w - 40
      function wave(i, j, k, s) {
        return Math.sin(tau * s * (freq[i][j] / 36) * (k + 1)) * gains[i][j][k] / 100 *
          Math.sin(Math.PI * s)
      }
      function sound(i, j, s) {
        return wave(i, j, 0, s) + wave(i, j, 1, s) + wave(i, j, 2, s)
      }
      // A note begins on its own third of the picked voice. A harmonic
      // shares the entire duration of the picked note.
      const [gather, spread] = a.division(u), [combine, separate] = a.division(v)
      const amp = Math.min(71, h * .105)
      for (let i = 0; i < 3; i++) {
        const origin = mix(mix(cy, ys[i], t), ys[voice], gather)
        const band = mix(mix(origin, ys[i], spread), ys[note], combine)
        const y = mix(band, ys[i], separate)
        const ahead = (s) => {
          let level
          if (combine > 0) {
            level = mix(
              mix(sound(voice, i, s), sound(voice, note, s), combine),
              wave(voice, note, i, s),
              separate,
            )
          } else if (gather === 1) {
            return [left + width * mix((i + s) / 3, s, spread), y - amp * sound(voice, i, s)]
          } else {
            const q = Math.min(s * 3, 2.999999), j = Math.floor(q), f = q - j
            const own = sound(i, j, f)
            const sum = t === 1 ? own : (sound(0, j, f) + sound(1, j, f) + sound(2, j, f)) * .57
            level = mix(mix(sum, own, t), sound(voice, j, f), gather)
          }
          return [left + s * width, y - amp * level]
        }
        const [startX] = ahead(0), [endX] = ahead(1)
        a.line(startX, y, endX, y, 1)
        // At a shared trace there is only one colour. Keep it through
        // the cut, even when the same pixels change drawing order.
        const voiceInk = tint(tint(ink[2], ink[i], t), ink[voice], gather)
        const noteInk = tint(tint(voiceInk, ink[i], spread), ink[note], combine)
        path(
          Math.min(600, Math.max(180, Math.ceil(endX - startX))),
          ahead,
          2,
          tint(noteInk, ink[i], separate),
        )
        // Identity belongs to a voice or a note, never to the slot that
        // happens to hold its name. Keep each parent as a return address.
        const namesHere = [voices[i], names[voice][i], harmonics[i]]
        const tags = ['track-', 'note-', 'partial-']
        const levels = [t, spread, separate], parents = [voice, note, -1]
        for (let k = 0; k < 3; k++) {
          const selected = parents[k] === i, into = [u, v, 0][k]
          const extent = levels[k] * (selected ? 1 : 1 - [gather, combine, 0][k])
          if (!extent) continue
          const parked = selected ? into : 0
          const tx = mix(startX + 64, left + 64 + 92 * k, parked)
          const ty = mix(y - Math.min(52, h * .1), 18, parked)
          const [lx, ly, f] = branch(a, [startX, y], [tx, ty], extent)
          const b = button(
            tags[k] + i,
            namesHere[k],
            lx,
            ly,
            128,
            () => {
              if (k + 1 === a.depth) choose(i)
              else if (k + 2 === a.depth) back()
            },
            '',
            f,
          )
          b.style.color = colour(ink[i])
          b.style.textAlign = 'left'
          b.inert = f !== 1 || d < k + 1 || d > k + 2
          if (parked > 0) {
            // Keep the parked controls from stealing one another's hits.
            b.style.width = (128 - 50 * parked) + 'px'
            b.style.marginLeft = -25 * parked + 'px'
          } else b.style.marginLeft = '0px'
          if (k !== 2) continue
          const g = gains[voice][note][i]
          b.role = 'slider'
          b.ariaValueNow = g
          b.ariaValueMin = 0
          b.ariaValueMax = 100
          b.ariaLabel = namesHere[k] + ' gain'
          b.onkeydown = (e) => {
            const delta = {
              ArrowRight: 1,
              ArrowUp: 1,
              ArrowLeft: -1,
              ArrowDown: -1,
              Home: -100,
              End: 100,
            }[e.key]
            if (delta) {
              e.preventDefault()
              gain(i, g + delta)
            }
          }
          const p = ahead(g / 100)
          const gy = mix(p[1], y, separate)
          a.dot(p[0], gy, 12 * separate, ink[i])
          const [gx, hy, amount] = branch(
            a,
            [p[0], gy],
            [w - left - 26, y - Math.min(52, h * .1)],
            separate,
          )
          caption('gain-' + i, g + '%', gx, hy, 52, 'mono mid', amount)
        }
        // At a note boundary the playhead rejoins its own baseline.
        // The next one departs from the corresponding start.
        if (!a.quiet) {
          const phase = active * 3, beat = Math.floor(phase), sub = phase - beat
          const fraction = gather === 1 ? sub : active
          const idle = ctx ? Math.min(1, Math.max(0, (ctx.currentTime - start) * 8)) : 0
          const head = combine === 1 ? note : i
          const energy = gather < 1 || head === beat ? Math.sin(Math.PI * sub) : 0
          const size = 7 * Math.min(1, energy * 7) * idle
          if (size > 0) a.dot(...ahead(fraction), size, 0xffffff)
        }
      }
    },
  }
}

function station(a, core) {
  const {
    line,
    path,
    dot,
    caption,
    button,
    place,
    steps,
    enter,
    back,
    invalidate,
    mix,
    ink,
  } = a
  const people = [
    ['Desi', 'Ready', 'Drawing routes', 'Joined design', 'Plotted the exchange', 'Opened review'],
    [
      'Nova',
      'Reviewing',
      'Station details',
      'Opened a map',
      'Followed the path',
      'Shared a sample',
    ],
    ['Astra', 'Busy', 'Testing delivery', 'Started replay', 'Checked the queue', 'Sent a receipt'],
  ]
  const routes = ['Map review', 'Message receipt', 'Shared replay']
  const logs = people.map(() => ''), commands = people.map(() => '')
  let who = 0, focus = false, via = null
  const rails = []
  let over = -1
  const order = () => [who, (who + 1) % 3, (who + 2) % 3]
  const partner = (i, j) => routes[i + j - 1]
  // Travel toward the selected collaborator on their existing rail.
  // Only the labels sharing that address change. Keep the map in view.
  const ride = a.travel([0])
  let destination = null, railIndex = 0, prior = null
  let presentation = 0, depth = a.depth, held = null
  function cancel() {
    held = null
    core.lorien_station_cancel()
  }
  function retire() {
    cancel()
    presentation++
  }
  function follow(id) {
    if (id === who || destination !== null) return
    retire()
    destination = id
    railIndex = order().indexOf(id)
    prior = who
    ride.to([0], 0, 0)
    ride.to([1], performance.now(), a.quiet ? 0 : 660)
    invalidate()
  }
  function forward() {
    if (destination !== null) return
    if (!a.depth) enter('station')
    else if (a.depth === 1) {
      focus = true
      enter(people[who][0])
    }
  }
  function pick(x, y) {
    let best = 15, index = -1
    for (const [i, [p, q, r]] of rails.entries()) {
      const dist = Math.min(a.distance(x, y, ...p, ...q), a.distance(x, y, ...q, ...r))
      if (dist < best) {
        best = dist
        index = i
      }
    }
    return index
  }
  function inside(x, y) {
    return x >= 0 && x < a.width && y >= 0 && y < a.height
  }
  const rail = (x, y) => a.depth ? pick(x, y) : -1
  const slot = (i) => i < 0 ? 0 : 7 + i
  const subject = (i) => i > 0 ? order()[i] : who
  function visit(id) {
    if (id === who) forward()
    else follow(id)
  }
  function run(text) {
    const cmd = text.trim().toLowerCase(), p = people[who]
    const dest = people.findIndex((s) => 'open ' + s[0].toLowerCase() === cmd)
    if (dest >= 0) {
      follow(dest)
      focus = true
    } else {
      const choices = {
        help: 'tasks · log · links · open NAME · back',
        tasks: p[2] + '  /  ' + p[1],
        log: p.slice(3).join(' → '),
        links: order().slice(1).map((i) => people[i][0] + ' · ' + partner(who, i)).join('\n'),
        back: '',
      }
      logs[who] = Object.hasOwn(choices, cmd) ? choices[cmd] : 'Unknown command. Try help.'
    }
    if (cmd === 'back') back()
    invalidate()
  }
  return {
    forward,
    running: () => destination !== null,
    get presentation() {
      return destination === null ? presentation : null
    },
    get travelling() {
      return destination !== null
    },
    hover(x, y) {
      const next = rail(x, y)
      if (next !== over) {
        over = next
        invalidate()
      }
    },
    press(x, y) {
      cancel()
      if (destination !== null || !inside(x, y)) return
      const i = rail(x, y), to = subject(i)
      if (!core.lorien_station_press(slot(i))) return
      const gesture = {
        cancel() {
          if (held === gesture) cancel()
        },
        end(u, v) {
          if (held !== gesture) return
          held = null
          const hit = inside(u, v) ? slot(rail(u, v)) : -1
          if (core.lorien_station_release(hit) && depth === a.depth) visit(to)
        },
      }
      held = gesture
      return gesture
    },
    hit(x, y) {
      visit(subject(rail(x, y)))
      return true
    },
    draw(now) {
      ride.advance(now, a.quiet)
      const progress = ride.values[0]
      const [arrive, leave] = a.division(progress)
      const open = 1 - arrive + leave
      if (destination !== null && arrive === 1) {
        who = destination
        via = prior
        if (a.depth === 2) a.retarget(people[who][0])
        if (!ride.moving) destination = null
      }
      const { width: w, height: h, depth: d } = a, cy = h / 2, cx = w / 2
      // One playhead from the closed station through the map into the console.
      const ptr = core.lorien_station((steps[0] + steps[1]) / 2)
      if (!ptr) throw Error('Invalid station progress')
      if (depth !== d) {
        retire()
        depth = d
      }
      const token = destination === null ? presentation : null
      const action = (fn) => (event) => {
        if (token === presentation && d === a.depth && destination === null) fn(event)
      }
      const packet = new Float64Array(core.memory.buffer, ptr, 30)
      const site = (i) => [packet[3 * i] * w, packet[3 * i + 1] * h, packet[3 * i + 2]]
      const t = packet[5], u = packet[14]
      const [name, state, task, ...events] = people[who]
      const r = Math.min(87, w * .184, h * .21)
      a.heading(
        'Liminal   /   Offline sample',
        name + '  ·  ' + state,
        task,
        d === 0 ? 'Enter station →' : d === 1 ? 'Use console →' : 'Return to map ↩',
        action(d === 2 ? back : forward),
        via === null ? null : '↩ ' + people[via][0],
        action(() => follow(via)),
        d === 2,
      )
      const root = site(0).slice(0, 2)
      const nodes = order()
      for (let i = 0; i < 3; i++) {
        // The arc is local ink around the folded address. As it opens,
        // the same endpoints serve the stroke, its label and the hit test.
        const [tx, y, spread] = site(slot(i))
        const sx = mix(cx, root[0], spread), sy = mix(cy, root[1], spread)
        const elbow = Math.min(mix(cx, w * .46, spread), sx + Math.abs(y - sy))
        const endpoint = (s) => {
          const angle = tau * (s * .30 + i / 3) - Math.PI / 2
          const radius = r * (1 - spread)
          const fraction = Math.min(1, s * 2)
          const x = s < .5 ? mix(sx, elbow, fraction) : mix(elbow, tx, 2 * s - 1)
          return [x + Math.cos(angle) * radius, mix(sy, y, fraction) + Math.sin(angle) * radius]
        }
        rails[i] = [endpoint(0), endpoint(.5), endpoint(1)]
        const width = mix(6, over === i ? 4 : 2.5, t)
        if (t === 1) {
          const [p, q, r] = rails[i]
          line(...p, ...q, width, ink[i])
          line(...q, ...r, width, ink[i])
        } else path(64, endpoint, width, ink[i])
        if (destination !== null && i === railIndex) {
          const marker = endpoint(1 - arrive)
          const [mx, my] = marker
          dot(mx, my, 20 * Math.sin(arrive * Math.PI), ink[i])
          dot(mx, my, 11 * Math.sin(arrive * Math.PI), 0x101d2e)
          const tag = people[destination][0]
          if (arrive < 1) {
            caption(
              'rider',
              tag,
              mx,
              my + 32 * Math.sin(arrive * Math.PI),
              85,
              'mid',
              Math.sin(arrive * Math.PI),
            )
          }
        }
        const [x, b] = endpoint(1)
        dot(x, b, mix(6, 13, t), ink[i])
        if (t > 0) {
          // A button belongs to the route, even when another route later
          // occupies the same rail under a held pointer.
          const from = who, other = nodes[i]
          const label = i ? people[other][0] : 'Activity'
          const control = button(
            'route-' + from + '-' + other,
            label,
            x,
            b - 21 * t * (i ? open : 1),
            86,
            action(() => visit(other)),
            'mid',
            t * (i ? open : 1),
          )
          control.style.color = colour(ink[i])
          control.inert = d === 0 || destination !== null || (!i && d === 2)
          if (i && u < 1) {
            const [rx, ry, rf] = branch(
              a,
              [x, b],
              [Math.min(tx, w - 68), b + 21],
              t * (1 - u) * open,
            )
            caption(
              'reason-' + i,
              partner(who, other),
              rx,
              ry,
              132,
              'mid dim',
              rf,
            )
          }
        }
      }
      // The middle activity stroke supplies the timeline. Its three
      // readings travel with the original strokes to their own slots.
      const dx = r * .54
      const tip = (i) => cx + dx * (.27 + .33 * ((i + who) % 3))
      const row = site(1)[1]
      line(
        site(1)[0] - dx * (1 - t),
        row,
        mix(tip(1), w * .73, t),
        row,
        mix(4, 1.4, t),
        tint(ink[1], 0x59778d, t),
      )
      dot(...root, 34, ink[0])
      dot(...root, 24, 0x101d2e)
      for (let i = 0; i < 3; i++) {
        // The local offset of each small stroke reaches zero at separation.
        const [x, y, spread] = site(1 + i)
        const x1 = x - dx * (1 - spread)
        const y1 = y + (i - 1) * mix(9, 14, spread) * (1 - spread)
        const x2 = i === 1 ? x1 : mix(tip(i), x1, t)
        line(x1, y1, x2, y1, 4 + 4 * t, ink[i])
        dot(x1, y1, 4 * t, 0x101d2e)
        if (u > 0) {
          const [tx, ty, extent] = site(4 + i)
          caption(
            'event-' + i,
            events[i],
            tx,
            mix(y1, ty, open),
            w * .218,
            'mid dim',
            extent * open,
          )
        }
      }
      if (t > 0 && u < 1) {
        button(
          'terminal',
          'Console',
          root[0],
          root[1] - 38 * t * (1 - u),
          76,
          action(forward),
          '',
          t * (1 - u),
        )
          .inert = d !== 1
      }
      if (u > 0) {
        const width = Math.min(w - 30, 640)
        const [rx, ry, rf] = branch(a, rails[0][2], [cx, h * .674], u * open)
        const [fx, fy, ff] = branch(a, root, [cx, h * .86], u * open)
        caption(
          'reply',
          logs[who] || 'help · tasks · log · links · open NAME',
          rx,
          ry,
          width,
          'mono',
          rf,
        )
        const field = place(
          'command',
          'input',
          'Local command for ' + name,
          fx,
          fy,
          width,
          'mono',
          ff,
        )
        field.inert = u !== 1 || destination !== null
        field.autocomplete = 'off'
        field.spellcheck = false
        field.maxLength = 80
        field.placeholder = name.toLowerCase() + ' › help'
        if (field.dataset.who !== name) {
          field.value = commands[who]
          field.dataset.who = name
        }
        field.oninput = action(() => {
          commands[who] = field.value
        })
        field.onkeydown = action((e) => {
          if (e.key === 'Enter' && !e.isComposing && !e.repeat) {
            const text = field.value
            commands[who] = ''
            field.value = ''
            run(text)
          }
        })
        if (focus && u === 1 && destination === null) {
          field.focus({ preventScroll: true })
          focus = false
        }
      }
    },
  }
}
export const studies = {
  Plot: plot,
  Pulse: pulse,
  History: history,
  Mixer: mixer,
  Station: station,
}
