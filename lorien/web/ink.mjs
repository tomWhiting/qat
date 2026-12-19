// Relay describes attachments. Only Rust produces the rows consumed by WebGPU.
// Coordinates are stage-local until the host measures native text in the window.
export function recorder(wasm) {
  const memory = wasm.memory.buffer
  const input = new Float64Array(memory, wasm.commands(), 131072)
  let ticket, used, count, width, height, top, arranged
  function begin(w, h, offset) {
    ticket = wasm.begin()
    if (!ticket) throw Error('Presentation addresses exhausted')
    used = count = 0
    arranged = false
    width = w
    height = h
    top = offset
    return ticket
  }
  // Reserve six station addresses outside the frame-local sites.
  // Names, captions and stroke order cannot change their correspondence.
  function stations(from, to, t) {
    if (arranged || used + 26 > input.length) throw Error('Invalid station arrangement')
    input.copyWithin(26, 0, used)
    used += 26
    input[0] = 6
    input[1] = t
    arranged = true
    return Array.from({ length: 6 }, (_, i) => {
      input.set([from[i][0], from[i][1], to[i][0], to[i][1]], 2 + 4 * i)
      return ticket + 384 + i
    })
  }
  function at(parent, x, y, separation = 1) {
    if (count >= 383) throw Error('Attachment budget exhausted')
    input[used++] = 1
    input[used++] = parent
    input[used++] = x
    input[used++] = y
    input[used++] = separation
    return ticket + ++count
  }
  function start(owner, x, y, weight, colour, n) {
    if (owner === ticket) throw Error('A mark needs an owner')
    // The centre dot must start exactly at the retained station.
    const from = n === 1 && owner >= ticket + 384 ? owner : at(owner, x, y)
    input[used++] = 2
    input[used++] = from
    input[used++] = weight
    input[used++] = colour
    input[used++] = n
    input[used++] = x
    input[used++] = y
  }
  function line(owner, x, y, u, v, weight, colour) {
    start(owner, x, y, weight, colour, 2)
    input[used++] = u
    input[used++] = v
  }
  function dot(owner, x, y, diameter, colour) {
    start(owner, x, y, diameter, colour, 1)
  }
  function path(owner, n, sample, weight, colour) {
    if (n < 1) return
    const [x, y] = sample(0)
    start(owner, x, y, weight, colour, n + 1)
    for (let i = 1; i <= n; i++) {
      const [u, v] = sample(i / n, i)
      input[used++] = u
      input[used++] = v
    }
  }
  function region(centre, points, colour) {
    input.set([3, centre, 0, colour, points.length / 2], used)
    used += 5
    input.set(points, used)
    used += points.length
  }
  function quad(owner, dx, dy, w, h, c, id, clip) {
    input[used++] = 4
    input[used++] = owner
    input[used++] = dx
    input[used++] = dy
    input[used++] = w
    input[used++] = h
    input[used++] = c
    input[used++] = id
    input.set(clip, used)
    used += 4
  }
  function finish(strokes, fills, text) {
    const ptr = used <= input.length && wasm.present(ticket, used, width, height, top)
    ticket = 0
    if (!ptr) throw Error('Relay refused the drawing')
    const [lines, triangles, glyphs, behind] = new Uint32Array(memory, ptr, 4)
    let address = ptr + 16
    for (
      const [target, length] of [[strokes, lines * 8], [fills, triangles * 15], [text, glyphs * 12]]
    ) {
      target.set(new Float32Array(memory, address, length))
      address += target.byteLength
    }
    return [lines, triangles * 15, glyphs * 12, behind]
  }
  // The composition can only describe marks. Submission and the output
  // buffers belong to the host.
  const marks = Object.freeze({
    stations,
    at,
    line,
    dot,
    path,
    region,
    split: () => input[used++] = 5,
  })
  return { begin, at, marks, quad, finish }
}
