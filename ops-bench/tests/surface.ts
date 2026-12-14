// A panel may cover its subject only while floating. A resize that forces a
// different edge must leave the original choice available when space returns.
import { chooseEdge, fitSurface } from '../ui/surface.ts'

function check(ok: boolean, message: string) {
  if (!ok) throw Error(message)
}

const sizes = { sheet: { width: 412, height: 720 }, drawer: { height: 305 } }
const desktop = { width: 1404, height: 864 }
const phone = { width: 370, height: 820 }
const landscape = { width: 820, height: 370 }

// Explicit choices win over the automatic orientation used on resize.
// A narrow screen must not silently take a different edge.
for (const area of [desktop, phone, landscape, { width: 254, height: 216 }]) {
  for (const push of [true, false]) {
    for (const edge of ['left', 'right', 'top', 'bottom'] as const) {
      const initial = { edge: 'right' as const, push, sizes, inset: { x: 23, y: 51 } }
      const next = chooseEdge(area, initial, edge)
      const placed = fitSurface(area, next.edge, next.push, next.sizes)
      const sheet = edge === 'left' || edge === 'right'
      const fits = sheet ? area.width >= 488 : area.height >= 440
      check(placed.edge === edge, 'Direct choice of ' + edge)
      check(placed.pushed === (push && fits), 'Respect available push space at ' + edge)
      check(next.inset.x === 0 && next.inset.y === 0, 'Clear both floating offsets')
      check(
        next.sizes === sizes && initial.inset.x === 23 && initial.inset.y === 51,
        'Preview preserves the original layout and both size preferences',
      )
    }
  }
}

for (const edge of ['right', 'left', 'bottom', 'top'] as const) {
  const wide = fitSurface(desktop, edge, true, sizes)
  check(wide.edge === edge && wide.pushed, 'All edges must be available')
  const small = fitSurface(phone, edge, true, sizes)
  check(small.edge === (edge === 'top' ? 'top' : 'bottom') && small.pushed, 'Phone drawer')
  check(small.width === 370 && small.height === 305, 'Keep drawer preferences')
  const short = fitSurface(landscape, edge, true, sizes)
  check(short.edge === (edge === 'left' ? 'left' : 'right') && short.pushed, 'Landscape sheet')
  check(short.width === 412 && short.height === 370, 'Clamp sheet to available height')
  const restored = fitSurface(desktop, edge, true, sizes)
  check(restored.height === (restored.drawer ? 305 : 720), 'Retain requested height')
  const floating = fitSurface(phone, edge, false, sizes)
  check(!floating.pushed && floating.edge === edge, 'Floating stays on the selected edge')
  const tiny = fitSurface({ width: 254, height: 216 }, edge, true, sizes)
  check(
    !tiny.canPush && !tiny.pushed && tiny.width <= 254 && tiny.height <= 216,
    'No room to split',
  )
}
const sheet = fitSurface(desktop, 'right', false, { sheet: {}, drawer: {} })
check(sheet.height === desktop.height, 'Default sheet uses full height')
const over = { width: 3000, height: 3000 }
for (const edge of ['right', 'bottom'] as const) {
  const rect = fitSurface(desktop, edge, true, { sheet: over, drawer: over })
  const space = rect.drawer ? desktop.height - rect.height : desktop.width - rect.width
  check(space >= 180, 'Oversize push must leave the design visible')
}
