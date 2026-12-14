// Place the small whole-design feedback editor beside the Comment action.
//
// The editor sits level with the action that opened it, so the hand moves
// sideways from the glyph into the field. It opens inward from the rail,
// or outward when the rail is docked on the left and there is room. It
// never covers the rail or its launcher. The host owns the editor's
// contents, opening and folding. This only sets the viewport position.

/** Clearance from the viewport edge, matching the marked-editor placement. */
const MARGIN = 8

type Box = { left: number; top: number; right: number; bottom: number }

function gap(el: HTMLElement): number {
  const v = Number.parseFloat(getComputedStyle(el).getPropertyValue('--ob-gap'))
  return Number.isFinite(v) && v >= 0 ? v : 5
}

function overlaps(a: Box, b: Box): boolean {
  return a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

/**
 * Position `quick` in viewport pixels beside `anchor`, the rail's Comment
 * action, keeping clear of `rail`. Call again on reflow, resize or a change
 * of edge. Sets `--ob-feedback-side` (1 opens rightwards, -1 leftwards) so
 * the entry motion travels away from the action.
 */
export function placeFeedback(quick: HTMLElement, rail: HTMLElement, anchor: HTMLElement): void {
  const vw = document.documentElement.clientWidth || innerWidth
  const vh = document.documentElement.clientHeight || innerHeight
  const a = anchor.getBoundingClientRect()
  const r = rail.getBoundingClientRect()
  const w = quick.offsetWidth, h = quick.offsetHeight
  const g = gap(quick)
  const clampX = (x: number) => Math.max(MARGIN, Math.min(x, vw - w - MARGIN))
  const clampY = (y: number) => Math.max(MARGIN, Math.min(y, vh - h - MARGIN))

  // The rail occupies its own column. Clear its outer box, not just the action.
  const leftEdge = rail.dataset['edge'] === 'left'
  const right = Math.max(a.right, r.right) + g
  const left = Math.min(a.left, r.left) - g - w
  const fitsRight = right + w <= vw - MARGIN
  const fitsLeft = left >= MARGIN

  // Level the bottom of the editor with the action, so Send lines up with
  // Comment. On the top edge the column runs downward, so hang from its top.
  const level = rail.dataset['edge'] === 'top' ? a.top : a.bottom - h
  let x: number, y = clampY(level), side: 1 | -1

  if (leftEdge ? fitsRight : !fitsLeft && fitsRight) {
    x = right
    side = 1
  } else if (fitsLeft) {
    x = left
    side = -1
  } else {
    // Too narrow for a side placement. Stack above or below the rail,
    // whichever has more room, and keep the launcher uncovered.
    side = leftEdge ? 1 : -1
    x = clampX(leftEdge ? r.left : r.right - w)
    const above = r.top - g - h, below = r.bottom + g
    y = clampY(r.top - MARGIN >= vh - MARGIN - r.bottom ? above : below)
  }
  x = clampX(x)

  // A clamp can still push the editor across the rail on a short viewport.
  // Prefer moving it clear vertically, never across the launcher.
  const box = { left: x, top: y, right: x + w, bottom: y + h }
  if (overlaps(box, r)) {
    const above = r.top - g - h, below = r.bottom + g
    if (above >= MARGIN) y = above
    else if (below + h <= vh - MARGIN) y = below
  }

  quick.style.left = `${Math.round(x)}px`
  quick.style.top = `${Math.round(y)}px`
  quick.style.setProperty('--ob-feedback-side', String(side))
}
