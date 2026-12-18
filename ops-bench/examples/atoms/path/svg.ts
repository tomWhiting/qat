// One adapter. Geometry, identity and the score have no DOM dependency.
import type { Node, Path } from './path.ts'
const ns = 'http://www.w3.org/2000/svg'
function slot(parent: Element, index: number, name: string) {
  const old = parent.children[index]
  if (old?.localName === name) return old
  const item = document.createElementNS(ns, name)
  if (old) old.replaceWith(item)
  else parent.append(item)
  return item
}
function keep(parent: Element, count: number) {
  while (parent.childElementCount > count) parent.lastElementChild!.remove()
}
function trace(p: Path) {
  const a = p.points[0]!, b = p.points.at(-1)!
  const closed = a[0] === b[0] && a[1] === b[1] && p.length > 0
  return 'M' + p.points.map(([x, y]) => x + ',' + y).join('L') + (closed ? 'Z' : '')
}
function attributes(el: Element, props: Record<string, string | number>) {
  for (const [k, v] of Object.entries(props)) {
    if (el.getAttribute(k) !== String(v)) el.setAttribute(k, String(v))
  }
}

// Parent and slot are layout choices. Keep the actual graphic attached
// to the identity of its path, even across a split in a neighbouring slot.
const roots = new WeakMap<SVGSVGElement, WeakMap<object, Element>>()
export function draw(root: SVGSVGElement, node: Node) {
  const cache = roots.get(root) ?? new WeakMap<object, Element>()
  roots.set(root, cache)
  const seen = new Set<object>()
  const defs = slot(root, 0, 'defs')
  let clips = 0
  function render(parent: Element, n: Node, i: number) {
    if ('children' in n) {
      const g = slot(parent, i, 'g')
      const { translate = [0, 0], rotate = 0, scale = 1, opacity = 1, clip } = n.transform
      attributes(g, {
        transform: 'translate(' + translate + ') rotate(' + rotate + ') scale(' + scale + ')',
        opacity,
      })
      if (clip) {
        const id = root.id + '-cut-' + clips
        const mask = slot(defs, clips++, 'clipPath')
        mask.id = id
        attributes(slot(mask, 0, 'path'), { d: trace(clip), 'clip-rule': clip.style.rule })
        attributes(g, { 'clip-path': 'url(#' + id + ')' })
      } else g.removeAttribute('clip-path')
      n.children.forEach((child, j) => render(g, child, j))
      keep(g, n.children.length)
      return
    }
    const s = n.style
    let element = cache.get(n.id)
    if (!element || seen.has(n.id)) {
      element = document.createElementNS(ns, 'path')
      if (!seen.has(n.id)) cache.set(n.id, element)
    }
    seen.add(n.id)
    if (element !== parent.children[i]) parent.insertBefore(element, parent.children[i] ?? null)
    attributes(element, {
      d: trace(n),
      fill: s.fill ?? 'none',
      stroke: s.stroke ?? 'none',
      'stroke-width': s.width,
      'stroke-linecap': s.cap,
      'stroke-linejoin': s.join,
      'stroke-miterlimit': s.miterLimit,
      'stroke-dasharray': s.dash.join(' ') || 'none',
      'stroke-dashoffset': s.offset,
      'fill-rule': s.rule,
      opacity: s.opacity,
      'vector-effect': s.scaleStroke ? 'none' : 'non-scaling-stroke',
    })
  }
  render(root, node, 1)
  keep(defs, clips)
  keep(root, 2)
}
