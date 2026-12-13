// The second path moves independently of its landmark.
const strokes = {
  topic: ['M8 4H4v16h4m8-16h4v16h-4', 'M9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0'],
  review: [
    'M3 12v6q0 2 2 2h14q2 0 2-2v-6M10 12v3h4v-3',
    'M2.5 12V9q0-2 2-2h15q2 0 2 2v3zM8.5 7V5q0-1.5 1.5-1.5h4q1.5 0 1.5 1.5v2',
  ],
  forward: ['M4 12h16', 'M13 5l7 7-7 7'],
  side: ['M3 4h18v16H3Z', 'M9 4v16'],
  select: ['M3 9V4h5m8 0h5v5M3 15v5h5', 'M10 9l11 5-5 1.5L14 21Z'],
  write: ['M3 8v12h12l4-4', 'M8 15l1-4 9-9 3 3-9 9Z M16 4l3 3'],
  inbox: ['M4 4h13v10H9l-5 4Z', 'M10 18h6l4 3V9'],
  time: ['M3 7v5h5M3.4 11a8.8 8.8 0 1 1 3 8', 'M12 7v5l4 2'],
  keys: ['M3 6h18v12H3Z M6 10h.1m3.9 0h.1m3.9 0h.1m3.9 0h.1', 'M8 14h8'],
  hide: ['M4 4v16', 'M9 12h11m-5-5 5 5-5 5'],
  close: ['M6 6l12 12', 'M18 6 6 18'],
  back: ['M4 12h16', 'M11 5l-7 7 7 7'],
  link: ['M8 16l8-8', 'M10 7l2-2a5 5 0 0 1 7 7l-2 2M7 10l-2 2a5 5 0 0 0 7 7l2-2'],
  search: ['M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0', 'M15 15l6 6'],
  mic: ['M5 10v1a7 7 0 0 0 14 0v-1M12 18v4', 'M9 5a3 3 0 0 1 6 0v6a3 3 0 0 1-6 0Z'],
  export: ['M4 14v6h16v-6', 'M12 3v12l-4-4m4 4 4-4'],
  check: ['M3 12l6 6', 'M9 18 21 5'],
}
function glyph(name) {
  const [a, b] = strokes[name]
  return '<svg aria-hidden="true" viewBox="0 0 24 24"><path d="' + a + '"/><path d="' + b + '"/></svg>'
}
document.querySelectorAll('[data-icon]').forEach((el) =>
  el.insertAdjacentHTML('afterbegin', glyph(el.dataset.icon))
)
