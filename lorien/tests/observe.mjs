// Observe native calls independently of the study's reported renderer.
export async function observe(send) {
  await send('Page.addScriptToEvaluateOnNewDocument', {
    source: `
    const evidence = window.evidence={contexts:[],paper:0,frames:0,fills:0,strings:0,ink:0,errors:[]}
    function count(proto,key,inspect){
       const original=proto[key]
       proto[key]=function(...args){
         const out=original.apply(this,args)
         inspect(this,args)
         return out
       }
    }
    count(HTMLCanvasElement.prototype,'getContext',(_,args)=>evidence.contexts.push(args[0]))
    if(window.OffscreenCanvas)count(OffscreenCanvas.prototype,'getContext',(_,args)=>evidence.contexts.push('offscreen/'+args[0]))
    for(const op of ['stroke','fill','fillRect','fillText','drawImage']){
      count(CanvasRenderingContext2D.prototype,op,()=>evidence.paper++)
    }
    if(window.GPUQueue){
      let ink=0,strings=0
      count(GPUCanvasContext.prototype,'configure',(ctx,args)=>{
        window.submissions=args[0].device.queue
        window.loseDevice=()=>args[0].device.destroy()
        args[0].device.addEventListener('uncapturederror',e=>evidence.errors.push(e.error.message))
      })
      count(GPURenderPassEncoder.prototype,'setPipeline',(_,args)=>window.pipeline=args[0].label)
      count(GPURenderPassEncoder.prototype,'draw',(_,args)=>{
        if(!args[0] || !args[1] && args.length>1)return
        if(pipeline==='Lorien regions')evidence.fills++
        else if(pipeline==='Lorien glyphs')evidence.strings++
        else evidence.ink++
      })
      count(GPUQueue.prototype,'submit',(_,args)=>{if(!args[0].length)return
        evidence.frames++
        if(document.documentElement.dataset.study==='Relay' &&
          (evidence.ink===ink || evidence.strings===strings))evidence.errors.push('incomplete submission')
        ink=evidence.ink
        strings=evidence.strings})
    }
  `,
  })
}
