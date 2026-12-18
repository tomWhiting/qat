// Shared instanced segment shader. Only claim scenes the painter can
// render completely. A single unsupported attribute keeps the SVG view.
import { flatten } from './path.ts'
let surface = document.createElement('canvas'), W, H, dpr, paint
/* painter */
export function start(ready) {
  return accelerate((canvas, render, backend) => {
    if (backend !== 'webgpu') {
      paint = null
      ready(null)
      return
    }
    surface = canvas
    paint = render
    ready(canvas)
  })
}
export function drawGPU(scene, width, height) {
  if (!paint) return false
  W = width
  H = height
  dpr = Math.min(3, devicePixelRatio)
  const w = Math.round(W * dpr), h = Math.round(H * dpr)
  if (surface.width !== w || surface.height !== h) {
    surface.width = w
    surface.height = h
  }
  used = 0
  function visit(node, x, y, scale, angle) {
    const c = Math.cos(angle) * scale, s = Math.sin(angle) * scale
    if ('children' in node) {
      const { translate: [u, v] = [0, 0], rotate = 0, scale: k = 1, opacity = 1, clip } =
        node.transform
      return opacity === 1 && !clip &&
        node.children.every((child) =>
          visit(
            child,
            x + c * u - s * v,
            y + s * u + c * v,
            scale * k,
            angle + rotate * Math.PI / 180,
          )
        )
    }
    const pen = node.style
    if (
      pen.fill || pen.opacity !== 1 || pen.dash.length || pen.cap !== 'round' ||
      pen.join !== 'round' || !/^#[0-9a-f]{6}$/i.test(pen.stroke)
    ) return false
    const color = parseInt(pen.stroke.slice(1), 16)
    for (const points of flatten(node, dpr * Math.abs(scale) || 1)) {
      let a, b
      for (const [u, v] of points) {
        const tx = x + c * u - s * v, ty = y + s * u + c * v
        if (used === capacity) return false
        if (a !== undefined) {
          stroke(a, b, tx, ty, pen.width * (pen.scaleStroke ? Math.abs(scale) : 1), color)
        }
        a = tx
        b = ty
      }
    }
    return true
  }
  if (!visit(scene, 0, 0, 1, 0)) return false
  paint()
  return true
}
