// Each pair is drawn on a 24-unit grid. The first stroke is a landmark
// and the second can move independently. Accessible names live on the host.
const drawings = {
  // A folding rule and a pen open about the same rivet.
  review: [
    'M5 15h16v6H5a3 3 0 0 1 0-6Zm0 3h.1m5-3v2m4-2v1m4-1v2',
    'M4 12.5 13 6l6 1-3 4-3 2m-2-5.5 3 4.5',
  ],
  expand: ['M4 9v11h11M14 4h6v6', 'M9 15l11-11'],
  collapse: ['M4 9v11h11', 'M20 4 10 14m0-7v7h7'],
  hide: ['M21 4v16', 'M2 12h13l-5-5m5 5-5 5'],
  side: ['M3 4h18v16H3Z', 'M9 4v16'],
  dock: ['M3 4h18v16H3Z', 'M13 7h5v10h-5Z'],
  float: ['M20 7V4H4v15h4', 'M10 11h12v10H10Z'],
  split: ['M9 4H4v16h5M12 2v20', 'M15 4h5v16h-5'],
  close: ['M5 5l14 14', 'M19 5 5 19'],
  designs: ['M6 5l11-2 3 15', 'M4 7h12v14H4Zm3 10 2-3 2 1 2-4'],
  time: ['M3 7v5h5M3.4 11a8.8 8.8 0 1 1 3 8', 'M12 7v5l4 2'],
  back: ['M20 12H5', 'M11 5l-7 7 7 7'],
  forward: ['M4 12h15', 'M13 5l7 7-7 7'],
  select: ['M3 9V4h5m8 0h5v5M3 15v5h5', 'M11 10l11 5-5 1.5L15 22Z'],
  similar: ['M3 3h7v7H3Zm0 11h7v7H3Zm11 0h7v7h-7Z', 'M17.5 2l4.5 4.5-4.5 4.5L13 6.5Z'],
  write: ['M3 8v12h13', 'M8 15l1-4 9-9 3 3-9 9Z M16 4l3 3'],
  inbox: ['M4 4h13v10H9l-5 4Z', 'M10 18h6l4 3V9'],
  // Launch along the fold. The two slipstream lines stay behind.
  send: ['M2 16h4m-3 4h6', 'M3 9l17-5-5 17-3-9Z M12 12l8-8'],
  reply: ['M20 19c0-6-3-9-10-9H5', 'M10 4l-7 6 7 6'],
  stage: ['M3 14v6h18v-6M6 16h12', 'M6 10h12M6 5h12'],
  topic: ['M8 4H4v16h4m8-16h4v16h-4', 'M9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0'],
  link: ['M8 16l8-8', 'M10 7l2-2a5 5 0 0 1 7 7l-2 2M7 10l-2 2a5 5 0 0 0 7 7l2-2'],
  search: ['M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0', 'M15 15l6 6'],
  // The pen writes beside the waveform. A recording turns it into a stop.
  mic: ['M2 10v4m3-9v14m3-16v13m3-9v4', 'M11 20l1-4 7-8 3 3-7 8Zm6-10 3 3'],
  caret: ['M3 12h4m10 0h4', 'M8 4q4 0 4 3v10q0 3-4 3m8 0q-4 0-4-3M16 4q-4 0-4 3'],
  anchor: ['M12 9v12M3 13q0 6 9 8 9-2 9-8M8 12h8', 'M9 6a3 3 0 1 0 6 0a3 3 0 1 0-6 0'],
  append: ['M3 5h17M3 10h10M3 15h6', 'M13 17h8m-4-4v8'],
  listen: [
    'M2 11a7 7 0 0 1 14 0c0 4-3.5 5-4.5 8a4 4 0 0 1-7.5 0M5.5 11a3.5 3.5 0 0 1 7 0c0 3-3 3-3 5',
    'M19 6v12m3-9v6',
  ],
  pause: ['M5 4h4v16H5Z', 'M15 4h4v16h-4Z'],
  stop: ['M5 5h14v14H5Z', ''],
  keys: ['M3 6h18v12H3Z M6 10h.1m3.9 0h.1m3.9 0h.1m3.9 0h.1', 'M8 14h8'],
  help: ['M3 9V4h5m8 0h5v5M3 15v5h5m8 0h5v-5', 'M9 10a3 3 0 1 1 4 3q-1 .4-1 1m0 3v.1'],
  settings: ['M3 6h3m5 0h10M3 12h10m5 0h3M3 18h3m5 0h10', 'M8.5 4v4m7 2v4m-7 2v4'],
  export: ['M4 14v6h16v-6', 'M12 3v12l-4-4m4 4 4-4'],
  source: ['M7 6 2 12l5 6m10-12 5 6-5 6', 'M14 3l-4 18'],
  check: ['M3 12l6 6', 'M9 18 21 5'],
} as const

export type GlyphName = keyof typeof drawings

function known(name: string): name is GlyphName {
  return typeof name === 'string' && Object.hasOwn(drawings, name)
}

/** Unknown or inherited names emit no markup. Only registered paths can be drawn. */
export function glyph(name: string): string {
  if (!known(name)) return ''
  const [base, detail] = drawings[name]
  const cue = name === 'mic' ? '<rect x="13" y="9" width="8" height="8" rx="1"/>' : ''
  return '<svg class="ob-glyph" data-glyph="' + name +
    '" aria-hidden="true" focusable="false" viewBox="0 0 24 24"><path d="' + base +
    '"/><g><path d="' + detail + '"/></g>' + cue + '</svg>'
}

/** Refresh the host's own symbol only. Keep the button, label, badge and focus intact. */
export function installGlyphs(scope: ParentNode = document): void {
  function install(el: Element) {
    const name = el.getAttribute('data-icon') ?? ''
    const current = el.querySelector(':scope > svg.ob-glyph')
    if (current?.getAttribute('data-glyph') === name) return
    current?.remove()
    if (name) el.insertAdjacentHTML('afterbegin', glyph(name))
  }
  if (scope instanceof Element && scope.hasAttribute('data-icon')) install(scope)
  scope.querySelectorAll('[data-icon]').forEach(install)
}
