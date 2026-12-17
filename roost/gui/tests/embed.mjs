import assert from 'node:assert/strict'

// Exercise the public ESM API alongside the standalone client.
export async function embeds(js) {
  const result=await js(`(async()=>{
    const {surface,referenceType}=await import('/surface.mjs')
    const hosts=[document.createElement('div'),document.createElement('div')]
    document.body.append(...hosts)
    const a=surface(hosts[0]), b=surface(hosts[1],{references:false})
    await Promise.all([a.ready,b.ready])
    const first={key:'1',source:{page:7},text:'alpha **bravo** delta'}
    const second={key:'2',source:['test',2],text:'second'}
    a.replace([first,second])
    b.put({...first,text:'independent'})
    const row=a.element('1'), strong=row.querySelector('strong')
    a.replace([second,first])
    getSelection().selectAllChildren(strong)
    const ref=a.selection()
    const isolated=!b.selection()&&!b.element('1').querySelector('.link')
    const located=a.locate('1',ref)?.range?.toString()
    const raw=a.locate('1',{start:6,end:15,quote:'**bravo**'},{allowSource:true})
    const literal=raw?.range.toString()
    row.querySelector('button[aria-pressed]').click()
    a.put({...first,text:'new words'})
    const stale=!a.locate('1',ref)
    let invalid=0
    for(const bad of [[second,second],[{key:'x',source:1,text:null}]]) {
      try {a.replace(bad)}catch{invalid++}
    }
    const stable=a.size===2&&row===a.element('1')&&row.previousElementSibling===a.element('2')
    let links=0
    hosts[0].addEventListener('roost-link',()=>links++)
    const data=new DataTransfer()
    for(const raw of ['{','null','{}','x'.repeat(262145)]) {
      data.setData(referenceType,raw)
      row.dispatchEvent(new DragEvent('drop',{dataTransfer:data}))
    }
    a.put({...second,fold:'summary'})
    const passage={start:0,end:3,quote:'sec'}
    const passive=!a.locate('2',passage)&&!a.element('2').querySelector('details').open
    const revealed=a.locate('2',passage,{allowSource:true})?.range.toString()
    const stream={key:'tail',source:'live',text:'words already read'}
    const tail=a.put(stream)
    const start=tail.querySelector('p').firstChild
    getSelection().setBaseAndExtent(start,6,start,13)
    a.put({...stream,text:stream.text+' while the writer continues'})
    const kept=a.selection()?.quote
    a.put({...stream,text:stream.text+' **more**'})
    const formatted=tail.querySelector('strong')?.textContent
    const keptThroughFormat=a.selection()?.quote
    a.put({...stream,text:'changed **more**'})
    const noRetarget=!a.selection()
    const many='| One | Two |\\n| --- | --- |\\n'+'|||\\n'.repeat(1450)
    a.put({...first,text:many})
    const fallback=row.querySelector('.plain')?.textContent===many
    a.destroy()
    const intact=b.element('1').querySelector('.body').textContent
    b.destroy()
    hosts.forEach(h=>h.remove())
    return {ref,isolated,located,literal,kept,formatted,keptThroughFormat,noRetarget,passive,revealed,stale,stable,invalid,links,fallback,intact}
  })()`)
  assert.deepEqual(result,{
    ref:{source:{page:7},start:8,end:13,quote:'bravo'},isolated:true,located:'bravo',literal:'**bravo**',
    kept:'already',formatted:'more',keptThroughFormat:'already',noRetarget:true,passive:true,revealed:"sec",stale:true,stable:true,invalid:2,links:0,fallback:true,intact:'independent'
  })
  console.log('Two independent mounts, exact source offsets, reorder, stale ranges and malformed drops OK')
}

export async function pressure({call,evaluate:js}) {
  async function sample() {
    await js('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))')
    await call('HeapProfiler.collectGarbage')
    const {usedSize}=await call('Runtime.getHeapUsage')
    const {nodes}=await call('Memory.getDOMCounters')
    return {heapKiB:Math.round(usedSize/1024),nodes}
  }
  await js('roost.replace([])')
  const base=await sample()
  const stats=await js(`(async()=>{
    const make=i=>({key:String(i),source:{id:i},text:('row '+i+' ').padEnd(504,'sample ')})
    const rows=Array.from({length:512},(_,i)=>make(i))
    const start=performance.now()
    roost.replace(rows)
    const tail=roost.element('511')
    tail.scrollIntoView()
    const frame=()=>new Promise(r=>requestAnimationFrame(r))
    const initial=performance.now()-start
    await frame()
    await frame()
    const unchanged=rows.slice(0,-1).map(r=>roost.element(r.key).querySelector('.body'))
    const times=[]
    for(let i=0;i<120;i++) {
      const t=performance.now()
      roost.put({...rows.at(-1),text:'tail '+i})
      tail.getBoundingClientRect()
      times.push(performance.now()-t)
      if(i%8===7)await frame()
    }
    times.sort((a,b)=>a-b)
    const retained=unchanged.filter((old,i)=>old===roost.element(String(i)).querySelector('.body')).length
    const size=roost.size
    return {initial,p50:times[60],p95:times[114],size,retained}
  })()`)
  assert.equal(stats.size,512)
  assert.equal(stats.retained,511)
  const filled=await sample()
  assert.equal(await js('roost.replace([]);roost.size'),0)
  const cleared=await sample()
  console.log('Chrome JS heap and DOM after GC',JSON.stringify({base,filled,cleared}))
  console.log('512 rows, 252 KiB, 120 tail updates. All 511 other bodies retained. DOM + layout ms',
    JSON.stringify(stats,(_,v)=>typeof v==="number"?+v.toFixed(2):v))
}
