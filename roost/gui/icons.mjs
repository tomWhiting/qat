const paths={
  history:'M3 3v6h6M3 9a9 9 0 1 1 0 6m9-8v5l3 2',
  plus:'M12 5v14M5 12h14',
  link:'M10 13a5 5 0 0 0 7 .6l3-3a5 5 0 1 0-7-7L11.3 5M14 11a5 5 0 0 0-7-.6l-3 3a5 5 0 0 0 7 7l1.7-1.5',
  arrow:'M12 19V5m-6 6 6-6 6 6',
  side:'M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Zm4 0v16',
  search:'M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0Zm-2 5 6 6',
  down:'M5 9l7 7 7-7', right:'M9 5l7 7-7 7', close:'m6 6 12 12m0-12L6 18',
  up:'M5 15l7-7 7 7', stop:'M5 5h14v14H5z',
  copy:'M9 8h11v13H9zM5 16H4V3h11v1',
  check:'m4 12 5 5L20 6',
  code:'M8 7l-5 5 5 5M16 7l5 5-5 5M14 4l-4 16',
  command:'m4 6 6 6-6 6m9 0h7',
  message:'M6 4h12a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3h-8l-6 3v-4a3 3 0 0 1-1-2V7a3 3 0 0 1 3-3Z',
  follow:'M12 4v16m-7-7 7 7 7-7',
  download:'M5 14v5h14v-5M12 3v12m-5-5 5 5 5-5',
  retry:'M3 10a9 9 0 1 1 1 7M3 4v6h6',
  queue:'M4 6h16M4 12h10M4 18h7m7-4v7m-3-3 3 3 3-3',
  source:'M8 6H4v12h4M16 6h4v12h-4M10 15l4-6'
}
export function icon(name) {
  const svg=document.createElementNS('http://www.w3.org/2000/svg','svg')
  svg.setAttribute('viewBox','0 0 24 24')
  svg.setAttribute('aria-hidden','true')
  svg.setAttribute('fill','none')
  svg.setAttribute('stroke','currentColor')
  svg.setAttribute('stroke-linecap','round')
  svg.setAttribute('stroke-linejoin','round')
  svg.setAttribute('stroke-width','1.75')
  const line=document.createElementNS(svg.namespaceURI,'path')
  line.setAttribute('d',paths[name])
  svg.append(line)
  return svg
}
export function el(tag, cls='',text) {
  const node=document.createElement(tag)
  node.className=cls
  if(text!==undefined) node.textContent=text
  return node
}
export function button(title,name) {
  const b=el('button','icon')
  b.type='button'
  b.title=title
  b.setAttribute('aria-label',title)
  b.append(icon(name))
  return b
}
