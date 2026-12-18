// Optional adapter. A host embedding the surface can skip this entire module.
export function connect(key, endpoint='/room', context='') {
  async function post(op,n,body,signal) {
    const response=await fetch(endpoint,{
      method:'POST',body:JSON.stringify({op,n,body,context}),signal,
      headers:{'Content-Type':'application/json','Authorization':'Bearer '+key},
      credentials:'omit',redirect:'error',cache:'no-store'
    })
    if(!response.ok) throw Error(response.status===403?'Open the original Roost address.':'Adapter refused the request ('+response.status+')')
    return response
  }
  return {
    async device(signal) {
      const data=await (await post('device',1,'',signal)).json()
      if(data.error)throw Error(data.error)
      return data.hosts
    },
    async route(provider) {
      const data=await (await post('route',1,provider,AbortSignal.timeout(20000))).json()
      if(data.error)throw Error(data.error)
      return data
    },
    async sessions(n,all,query,cursor,signal) {
      const body=[all?'all':'here',cursor,query].join('\t')
      const page=await (await post('sessions',n,body,signal)).json()
      if(page.error)throw Error(page.error)
      return page
    },
    async command(op,n,body) {
      const result=await (await post(op,n,body,AbortSignal.timeout(15000))).json()
      if(result.error) throw Error(result.error)
      return result.slot
    },
    async watch(n,update,signal) {
      const response=await post('watch',n,'',signal)
      const reader=response.body.getReader()
      const decoder=new TextDecoder('utf-8',{fatal:true})
      let partial=''
      try {
        for(;;) {
          const {value,done}=await reader.read()
          if(done) throw Error('Host disconnected')
          partial+=decoder.decode(value,{stream:true})
          const lines=partial.split('\n')
          partial=lines.pop()
          if(partial.length>8*1024*1024) throw Error('View too large')
          for(const line of lines) {
            const frame=JSON.parse(line)
            if(frame.error) throw Error(frame.error)
            if(signal.aborted) return
            update(frame)
          }
        }
      } finally { await reader.cancel().catch(()=>{}) }
    }
  }
}
