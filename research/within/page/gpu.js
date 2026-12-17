// Opt in with ?gpu. Keep input live on the original canvas even during
// adapter startup and device loss. No GPU waits on the input path.
async function useGPU(){
  const adapter=await navigator.gpu?.requestAdapter()
  if(!adapter)return
  const layer=document.createElement('canvas')
  const context=layer.getContext('webgpu')
  if(!context)return
  const device=await adapter.requestDevice()
  const format=navigator.gpu.getPreferredCanvasFormat()
  const module=device.createShaderModule({code:`
    @group(0) @binding(0) var image: texture_2d<f32>;
    @vertex fn vertex(@builtin(vertex_index) i:u32)->@builtin(position) vec4f {
      let p=array(vec2f(-1,-1),vec2f(3,-1),vec2f(-1,3));
      return vec4f(p[i],0,1);
    }
    @fragment fn pixel(@builtin(position) p:vec4f)->@location(0) vec4f {
      return textureLoad(image,vec2i(p.xy),0);
    }
  `})
  const pipeline=await device.createRenderPipelineAsync({
    layout:'auto',vertex:{module,entryPoint:'vertex'},
    fragment:{module,entryPoint:'pixel',targets:[{format}]},
  })
  let binding
  let texture
  const stop=reason=>{
    if(gpu?.stop!==stop)return
    gpu=null
    console.warn('Returning to Canvas',reason)
    texture?.destroy()
    context.unconfigure()
    device.destroy()
    wasm.invalidate_surface()
    paint()
    layer.remove()
  }
  function send(rgba,x,y,width,height){
    const size=[canvas.width,canvas.height]
    if(!texture || texture.width!==size[0] || texture.height!==size[1]){
      texture?.destroy()
      layer.width=size[0]
      layer.height=size[1]
      texture=device.createTexture({size,format:'rgba8unorm',
        usage:GPUTextureUsage.TEXTURE_BINDING|GPUTextureUsage.COPY_DST})
      binding=device.createBindGroup({layout:pipeline.getBindGroupLayout(0),
        entries:[{binding:0,resource:texture.createView()}]})
      x=y=0
      width=size[0]
      height=size[1]
    }
    // Retain unchanged pixels across swapchain texture replacements.
    const start=4*(y*canvas.width+x)
    const end=start+4*((height-1)*canvas.width+width)
    device.queue.writeTexture({texture,origin:[x,y]},rgba.subarray(start,end),
      {bytesPerRow:canvas.width*4},[width,height])
    const commands=device.createCommandEncoder()
    const pass=commands.beginRenderPass({colorAttachments:[{
      view:context.getCurrentTexture().createView(),loadOp:'clear',storeOp:'store',
    }]})
    pass.setPipeline(pipeline)
    pass.setBindGroup(0,binding)
    pass.draw(3)
    pass.end()
    device.queue.submit([commands.finish()])
    if(!layer.isConnected)viewport.after(layer)
  }
  layer.setAttribute('aria-hidden','true')
  layer.style.cssText='position:absolute;left:0;top:0;pointer-events:none'
  layer.style.width=canvas.style.width
  layer.style.height=canvas.style.height
  device.lost.then(stop)
  device.onuncapturederror=e=>stop(e.error)
  gpu={send,stop,layer,device}
  try{
    context.configure({device,format,alphaMode:'opaque'})
    wasm.invalidate_surface()
    invalidate()
  }catch(error){stop(error)}
}
if(new URLSearchParams(location.search).has('gpu'))useGPU().catch(console.warn)
