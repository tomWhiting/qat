// A local job owns its clock-independent results. The terminal is one
// client of that job. Neither looking at it nor keeping it starts a copy.
export function session(id, name, task, probe) {
  const rows = [], history = [], entries = []
  const add = (list, value, max) => {
    list.push(value)
    if (list.length > max) list.shift()
  }
  const write = (text) => add(rows, { text }, 80)
  const job = {
    id,
    name,
    task,
    history,
    entries,
    rows,
    running: true,
    count: 0,
    failed: 0,
    sample: null,
    tick() {
      if (!job.running) return
      run(1)
      const result = entries.at(-1)
      write(job.running ? result + '  ·  ' + job.sample.detail : result)
    },
    command(text) {
      const input = text.trim().slice(0, 128)
      if (!input) return ''
      add(history, input, 32)
      const [verb, amount, extra] = input.split(/\s+/)
      const execute = () => {
        if (extra || (amount && verb !== 'run' && verb !== 'tail')) return 'Usage: help'
        switch (verb) {
          case 'help':
            return 'status   pause   resume   run [1–128]   tail [1–16]   clear'
          case 'status':
            return status()
          case 'pause':
            job.running = false
            return status()
          case 'resume':
            job.running = true
            return status()
          case 'clear':
            rows.length = 0
            return ''
          case 'run':
          case 'tail': {
            const n = amount === undefined ? (verb === 'tail' ? 5 : 1) : Number(amount)
            const max = verb === 'tail' ? 16 : 128
            if (!/^[1-9]\d*$/.test(amount ?? '1') || n > max) return 'Usage: ' + verb + ' 1–' + max
            if (verb === 'tail') return entries.slice(-n).join('\n')
            run(n)
            return status()
          }
          default:
            return 'Unknown command. Type help.'
        }
      }
      const out = execute()
      if (out) {
        write('› ' + input)
        for (const row of out.split('\n')) write(row)
      }
      return out
    },
  }
  function status() {
    return (job.running ? 'Running' : 'Paused') + ' · ' + job.failed + ' failed · ' +
      (entries.at(-1) ?? 'Ready')
  }
  function run(count) {
    for (let i = 0; i < count; i++) {
      job.count++
      try {
        job.sample = probe(job.count)
        add(entries, '#' + job.count + '  ' + job.sample.result, 64)
      } catch (error) {
        job.failed++
        job.running = false
        add(entries, '#' + job.count + '  ' + error.message, 64)
        break
      }
    }
  }
  return job
}

// Each result carries a small drawing of the actual case in unit coordinates.
// Copy the samples before returning the borrowed Wasm buffers.
export function lab(core) {
  const { memory, lorien_distance: distance, lorien_rows: rows, lorien_sources: sources } = core
  function read(p, n) {
    if (!p) throw Error('Core refused this placement')
    return new Float64Array(memory.buffer, p, n)
  }
  const wave = (n) => .5 + .46 * Math.sin(n * .37)
  function equal(x, y) {
    if (!(Math.abs(x - y) < 1e-7)) throw Error('Expected ' + y + ', got ' + x)
  }
  function curve(n, lane) {
    const p = core.lorien_pose(
      480,
      240,
      .22 + .56 * wave(n),
      .47,
      1,
      0,
      .25 + .72 * wave(n + 3),
      .62,
      0,
      0,
      .5,
    )
    const count = core.lorien_count()
    const data = read(p, 6 * count).subarray(lane * count * 2)
    const point = (x, y) => [x / 480, y / 240]
    const path = Array.from({ length: count }, (_, i) => point(data[2 * i], data[2 * i + 1]))
    const f = lane === 0 ? .3 + .4 * wave(n) : wave(n + lane * 4)
    const [x, y, dx, dy] = read(core.lorien_anchor(lane, f), 4)
    equal(Math.hypot(dx, dy), 1)
    const near = core.lorien_nearest(lane, x, y)
    equal(near, f)
    const paths = [path]
    if (lane === 0) paths.push([point(x - dx * 66, y - dy * 66), point(x + dx * 66, y + dy * 66)])
    // Preserve angles when the surface changes aspect ratio. The
    // returned coordinates are normalised against a square case extent.
    const mark = point(x, y)
    let left = 1, right = 0, top = 1, bottom = 0
    for (const [x, y] of path) {
      left = Math.min(left, x)
      right = Math.max(right, x)
      top = Math.min(top, y)
      bottom = Math.max(bottom, y)
    }
    const extent = Math.max((right - left) * 2, bottom - top, .1)
    const local = (
      [x, y],
    ) => [.5 + (x * 2 - left - right) / extent, .5 + (y - (top + bottom) / 2) / extent]
    return {
      paths: paths.map((p) => p.map(local)),
      marks: [local(mark)],
      square: true,
      detail: 'Point (' + x.toFixed(1) + ', ' + y.toFixed(1) + ')',

      result: lane === 0
        ? 'Bearing ' + Math.round(180 * Math.atan2(dy, dx) / Math.PI) + '°'
        : (lane === 1 ? 'Anchor ' : 'Nearest ') + (100 * f).toFixed(1) + '%',
    }
  }
  const jobs = [
    session('nova', 'Nova', 'Tracing anchors', (n) => curve(n, 1)),
    session('iris', 'Iris', 'Splitting waves', (n) => {
      const f = wave(n + 5)
      const [, width, fan, , ...ys] = read(sources(500, 300, .5, f), 7)
      equal(ys[1], 150 + 18 * fan)
      equal(ys[2] - ys[1], ys[1] - ys[0])
      if (!(width > 0 && fan >= 0 && fan <= 1)) throw Error('Invalid span')
      const paths = ys.map((y, k) =>
        Array.from({ length: 81 }, (_, i) => {
          const x = i / 80
          return [x, y / 300 + .09 * Math.sin(Math.PI * x) * Math.sin((k + 2) * Math.PI * x * 2)]
        })
      )
      return {
        paths,
        marks: paths.map((p) => p[40]),
        detail: 'Span ' + Math.round(width) + ' px',
        result: 'Spacing ' + (ys[2] - ys[1]).toFixed(1) + ' px',
      }
    }),
    session('sol', 'Sol', 'Checking distances', (n) => {
      const f = wave(n + 2), y = .15 + .7 * f, x = .5 + .35 * Math.sin(n * .29)
      const d = distance(x, y, .08, .5, .92, .5)
      equal(d, Math.abs(y - .5))
      return {
        paths: [[[.08, .5], [.92, .5]], [[x, .5], [x, y]], [[.08, .5], [x, y], [.92, .5]]],
        marks: [[x, y], [x, .5]],
        detail: 'Foot (' + x.toFixed(2) + ', 0.50)',
        result: 'Distance ' + d.toFixed(3),
      }
    }),
    session('echo', 'Echo', 'Finding nearest points', (n) => curve(n, 2)),
    session('vale', 'Vale', 'Dividing regions', (n) => {
      const h = 120 + 360 * wave(n), k = 7
      const pos = read(rows(0, h, k), k)
      const paths = Array.from(pos, (v, i) => {
        equal(v, h * (i + .5) / k)
        const x = v / h
        return [[x, .5 - h / 1100], [x, .5 + h / 1100]]
      })
      return {
        paths,
        marks: paths.map((p, i) => [p[0][0], .5 + .1 * Math.sin(n * .4 + i)]),
        detail: '7 rows in ' + Math.round(h) + ' px',
        result: 'Row height ' + (h / k).toFixed(1) + ' px',
      }
    }),
    session('kite', 'Kite', 'Following tangents', (n) => curve(n, 0)),
  ]
  for (const job of jobs) {
    for (let n = 0; n < 4; n++) job.tick()
  }
  return jobs
}
