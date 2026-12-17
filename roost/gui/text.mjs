import {el,button} from './icons.mjs'

// No parser-generated HTML. Each visible text node retains its exact
// UTF-16 start in the supplied message, including inside tables and fences.
export async function lexer(url=new URL('lexer.wasm',import.meta.url)) {
  const response=await fetch(url)
  if(!response.ok) throw Error('Syntax engine unavailable')
  const {instance:{exports:w}}=await WebAssembly.instantiate(await response.arrayBuffer())
  const encoder=new TextEncoder(), decoder=new TextDecoder('utf-8',{fatal:true,ignoreBOM:true})
  return (language,text,run)=>{
    if(!language||language.length>64||text.length>65536) return false
    const bytes=new Uint8Array(w.memory.buffer,w.input(),65536)
    const prefix=encoder.encodeInto(language,bytes).written
    const {read,written}=encoder.encodeInto(text,bytes.subarray(prefix))
    if(read!==text.length) return false
    const n=w.lex(prefix,prefix+written)
    if(!n||n>1400) return false
    const spans=new Uint32Array(w.memory.buffer,w.output(),2*n)
    let from=0
    for(let i=0;i<spans.length;i+=2) {
      const to=spans[i]
      run(decoder.decode(bytes.subarray(prefix+from,prefix+to)),spans[i+1])
      from=to
    }
    return true
  }
}

export function renderText(text,origins,highlight,raw=false) {
  const container=el('div','body')
  let count=0
  function append(parent,value,start) {
    if(++count>2400) throw RangeError('Presentation budget')
    const node=document.createTextNode(value)
    origins.set(node,start)
    parent.append(node)
  }
  function plain() {
    count=0
    container.replaceChildren()
    container.className='body plain'
    append(container,text,0)
    return container
  }
  if(raw||text.length>65536) return plain()
  function inline(parent,value,start) {
    let at=0
    for(const match of value.matchAll(/`([^`\n]+)`|\*\*([^*\n]+)\*\*/g)) {
      if(match.index>at) append(parent,value.slice(at,match.index),start+at)
      const isCode=match[1]!==undefined
      const tag=el(isCode?'code':'strong')
      append(tag,match[1]??match[2],start+match.index+(isCode?1:2))
      parent.append(tag)
      at=match.index+match[0].length
    }
    if(at<value.length) append(parent,value.slice(at),start+at)
  }
  function code(lang,start,end) {
    const block=el('div','block'), pre=el('pre'), header=el('div','language',lang||'Text')
    const copy=button('Copy code','copy')
    const body=text.slice(start,end)
    copy.onclick=async()=>{
      try {
        await navigator.clipboard.writeText(body)
        copy.title='Copied'
        copy.setAttribute('aria-label','Copied')
      } catch { copy.title='Select the code to copy it'; window.getSelection()?.selectAllChildren(pre) }
    }
    header.append(copy)
    block.append(header,pre)
    container.append(block)
    let pos=start
    if(!highlight?.(lang,body,(value,style)=>{
      const run=style?el('span','s'+style):pre
      append(run,value,pos)
      if(run!==pre) pre.append(run)
      pos+=value.length
    })) append(pre,body,start)
  }
  function cells(line) {
    if(!line.includes('|') || line.includes('\\|') || line.includes('`')) return []
    const result=[]
    let offset=0
    for(const part of line.split('|',35)) {
      if(result.length>32) return []
      if(part.trim() || !(offset===0 || offset+part.length===line.length)) {
        result.push({value:part.trim(),start:offset+part.length-part.trimStart().length})
      }
      offset+=part.length+1
    }
    return result
  }
  try {
    const lines=text.split('\n')
    if(lines.length>1800) return plain()
    let at=0, i=0, paragraph
    function next(){at+=lines[i++].length+1}
    while(i<lines.length) {
      const line=lines[i]
      if(!line.trim()) {next();paragraph=null;continue}
      const open=line.match(/^ {0,3}(`{3,}|~{3,})\s*([^\s]*)/)
      if(open) {
        next()
        const start=at
        while(i<lines.length&&!lines[i].trim().startsWith(open[1])) next()
        code(open[2],start,Math.min(at,text.length))
        if(i<lines.length) next()
        paragraph=null
        continue
      }
      const divider=cells(lines[i+1]||'')
      if(divider.length>1&&divider.length<=32&&divider.every(c=>/^:?-{3,}:?$/.test(c.value))&&cells(line).length===divider.length) {
        const wrap=el('div','table'), table=el('table')
        let head=true
        while(i<lines.length) {
          const parts=cells(lines[i])
          if(parts.length!==divider.length) break
          const tr=el('tr')
          parts.forEach(({value,start},j)=>{
            const d=divider[j].value
            const col=el(head?'th':'td',d.endsWith(':')?(d.startsWith(':')?'center':'right'):'')
            if(!value&&++count>2400) throw RangeError('Presentation budget')
            inline(col,value,at+start)
            tr.append(col)
          })
          table.append(tr)
          next()
          if(head) {next();head=false}
        }
        wrap.append(table)
        container.append(wrap)
        paragraph=null
        continue
      }
      const title=line.match(/^(#{1,6})\s+/)
      if(title) {
        const h=el('h'+Math.min(6,title[1].length+2))
        inline(h,line.slice(title[0].length),at+title[0].length)
        container.append(h)
        paragraph=null
      } else {
        if(!paragraph){paragraph=el('p');container.append(paragraph)}
        else append(paragraph,'\n',at-1)
        inline(paragraph,line,at)
      }
      next()
    }
    return container
  } catch(error) {
    if(error instanceof RangeError) return plain()
    throw error
  }
}
