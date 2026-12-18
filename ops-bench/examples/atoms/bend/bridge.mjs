// The two scores use a subset of the native API. A handle lives until the
// next reset. All numeric output is copied before the next Wasm call.
let api, ptr, view, high = 0
export async function init(bytes) {
  api = (await WebAssembly.instantiate(bytes)).instance.exports
  ptr = api.path_buffer()
  high = 0
  view = null
}
export const reserved = () => api.memory.buffer.byteLength
function buffer() {
  if (view?.buffer !== api.memory.buffer) {
    view = new Float64Array(api.memory.buffer, ptr, 3 * 65536 + 8)
  }
  return view
}
function call(op, args) {
  buffer().set(args)
  return execute(op, args.length)
}
function execute(op, count) {
  const n = api.path_call(op, count)
  if (n < 0) throw new RangeError(String.fromCharCode(...buffer().subarray(0, -n)))
  return n
}
export function reset(keep = 0) {
  high = call(0, [keep])
}
export const mark = () => high
function handle(h, id = h) {
  high = Math.max(high, h + 1)
  return { h, id }
}
export const line = (a, b) => handle(call(1, [...a, ...b]))
export const point = (at, r = 1) => handle(call(2, [...at, r]))
export const arc = (at, r, start, end) => handle(call(3, [...at, r, start, end]))
export const circle = (at, r, start = 0) => arc(at, r, start, start + 360)
export const path = (v, opts = {}) => {
  if (Array.isArray(v) && !opts.smooth) throw Error('The score bridge expects smooth knots')
  const h = Array.isArray(v) ? call(4, v.flat()) : v.h
  if (opts.id === undefined) return handle(h, v.id)
  const id = opts.id
  if (typeof id !== 'string' && !Number.isSafeInteger(id)) {
    throw new RangeError('path.id = ' + String(id))
  }
  return handle(
    call(15, typeof id === 'string' ? [h, 1, ...new TextEncoder().encode(id)] : [h, 0, id]),
    id,
  )
}
export const between = (a, b, t, mode = 'bend') =>
  handle(call(5, [a.h, b.h, t, Number(mode === 'straight')]), a.id)
export const trim = (p, a, b) => handle(call(6, [p.h, a, b]), p.id)
export function split(p, cuts) {
  const list = Array.isArray(cuts)
  if (!list && (!Number.isInteger(cuts) || cuts < 1)) throw new RangeError('split.count = ' + cuts)
  const start = call(7, list ? [p.h, 0, ...cuts] : [p.h, cuts])
  return Array.from(
    { length: list ? cuts.length + 1 : cuts },
    (_, i) => handle(start + i, typeof p.id + ':' + p.id + '/' + i),
  )
}
export const join = (ps) => handle(call(8, ps.map((p) => p.h)))
export const ink = (p, { stroke, width = -1 }) =>
  handle(call(9, [p.h, Number.parseInt(stroke.slice(1), 16), width]), p.id)
export function along(p, t) {
  call(10, [p.h, t])
  const [x, y, u, v, angle] = buffer()
  return { point: [x, y], direction: [u, v], angle }
}
export function length(p) {
  call(11, [p.h])
  return buffer()[0]
}
export const group = (children, transform = {}) => ({ children, transform })
export function samples(p, zoom = 1) {
  const size = call(12, [p.h, zoom])
  return buffer().slice(0, size)
}
// Both scores paint one contour per path. Keep the samples in the
// crossing format until the last step into the SVG adapter.
export function project(node, zoom = 1) {
  if (node.children) {
    return group(
      node.children.map((c) => project(c, zoom * Math.abs(node.transform.scale ?? 1))),
      node.transform,
    )
  }
  const mesh = samples(node, zoom)
  if (mesh[2] * 2 + 3 !== mesh.length) throw Error('Expected one contour in this score')
  return {
    ...node,
    mesh,
    style: {
      width: mesh[0],
      stroke: '#' + mesh[1].toString(16).padStart(6, '0'),
      fill: null,
      cap: 'round',
      join: 'round',
      dash: [],
      scaleStroke: false,
      rule: 'nonzero',
      opacity: 1,
      miterLimit: 10,
      offset: 0,
    },
  }
}
export function flatten(p) {
  const points = []
  for (let i = 3; i < p.mesh.length; i += 2) points.push([p.mesh[i], p.mesh[i + 1]])
  return [points]
}

// Saved paths use the reference JSON schema only at the persistence edge.
export function load(json) {
  const bytes = new TextEncoder().encode(json)
  const h = call(13, bytes)
  return handle(h, JSON.parse(json).id)
}
export function save(p) {
  const n = call(14, [p.h])
  return new TextDecoder().decode(Uint8Array.from(buffer().subarray(0, n)))
}

// Caller storage survives both arena resets and Wasm memory growth.
export function alongMany(p, fractions, zoom = 1, output) {
  const n = fractions.length
  if (!Number.isInteger(n) || n < 0 || n > 32768) throw new RangeError('along.count = ' + n)
  const out = output ?? new Float64Array(4 * n)
  if (!(out instanceof Float64Array) || out.length < 4 * n) throw new RangeError('along.output')
  const v = buffer()
  v[0] = p.h
  v[1] = zoom
  v.set(fractions, 2)
  const size = execute(16, n + 2)
  out.set(buffer().subarray(n + 2, n + 2 + size))
  return out
}

// Same argument order as between. No transient handles, pens or IDs.
export function sampleBetween(pairs, zoom = 1, output) {
  if (!Array.isArray(pairs) || pairs.length > 4096) throw new RangeError('between.count')
  const v = buffer()
  v[0] = zoom
  let i = 1
  for (const [a, b, t, mode = 'bend'] of pairs) {
    v[i++] = a.h
    v[i++] = b.h
    v[i++] = t
    v[i++] = mode === 'bend' ? 0 : mode === 'straight' ? 1 : NaN
  }
  const size = execute(17, i)
  if (output === undefined) return buffer().slice(0, size)
  if (!(output instanceof Float64Array) || output.length < size) {
    throw new RangeError('between.output = ' + size)
  }
  output.set(buffer().subarray(0, size))
  return output.subarray(0, size)
}
