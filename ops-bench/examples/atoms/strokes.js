// The painter sees only the visible strokes in CSS pixels. A dot has equal ends.
const capacity = 4096
const strokes = new Float32Array(8 * capacity)
let used = 0
export function stroke(x, y, u, v, width, c) {
  if (
    width <= 0 || Math.max(x, u) < -width || Math.max(y, v) < -width ||
    Math.min(x, u) > W + width || Math.min(y, v) > H + width
  ) return
  if (used === capacity) throw Error('Stroke budget exceeded')
  let i = 8 * used++
  strokes[i++] = x
  strokes[i++] = y
  strokes[i++] = u
  strokes[i++] = v
  strokes[i++] = width / 2
  strokes[i++] = (c >> 16) / 255
  strokes[i++] = ((c >> 8) & 255) / 255
  strokes[i] = (c & 255) / 255
}
function paper(canvas) {
  const ctx = canvas.getContext('2d')
  return () => {
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    ctx.clearRect(0, 0, W, H)
    ctx.lineCap = 'round'
    for (let i = 0; i < used * 8; i += 8) {
      const [x, y, u, v, r] = strokes.subarray(i, i + 5)
      ctx.strokeStyle = 'rgb(' + Math.round(strokes[i + 5] * 255) + ',' +
        Math.round(strokes[i + 6] * 255) + ',' + Math.round(strokes[i + 7] * 255) + ')'
      ctx.lineWidth = r * 2
      ctx.beginPath()
      if (x === u && y === v) {
        ctx.fillStyle = ctx.strokeStyle
        ctx.arc(x, y, r, 0, Math.PI * 2)
        ctx.fill()
      } else {
        ctx.moveTo(x, y)
        ctx.lineTo(u, v)
        ctx.stroke()
      }
    }
  }
}
const shader = `
struct Out {
  @builtin(position) pos: vec4f,
  @location(0) xy: vec2f,
  @location(1) size: vec2f,
  @location(2) rgb: vec3f
}
@group(0) @binding(0) var<uniform> view: vec4f;
@vertex fn vs(@builtin(vertex_index) index:u32, @location(0) ends:vec4f, @location(1) ink:vec4f) -> Out {
  let delta = ends.zw - ends.xy;
  let len = length(delta);
  let along = select(vec2f(1.,0.), delta/max(len,0.000001), len>0.000001);
  let corner = vec2f(f32(index & 1u), f32(index >> 1u));
  let margin = vec2f(ink.x + view.z);
  let p = mix(-margin,vec2f(len,0.)+margin,corner);
  let xy = ends.xy + along*p.x + vec2f(-along.y,along.x)*p.y;
  let pos = (xy+vec2f(0.,view.w))/view.xy*vec2f(2.,-2.)+vec2f(-1.,1.);
  return Out(vec4f(pos,0.,1.),p,vec2f(len,ink.x),ink.yzw);
}
@fragment fn fs(in:Out)->@location(0) vec4f {
  let d = length(in.xy-vec2f(clamp(in.xy.x,0.,in.size.x),0.));
  let a = clamp(0.5+(in.size.y-d)/view.z,0.,1.);
  return vec4f(in.rgb*a,a);
}`
export async function accelerate(install, layers) {
  const adapter = await navigator.gpu?.requestAdapter()
  if (!adapter) return layers?.unavailable()
  const device = await adapter.requestDevice()
  const gpu = document.createElement('canvas')
  const context = gpu.getContext('webgpu')
  const format = navigator.gpu.getPreferredCanvasFormat()
  const module = device.createShaderModule({ code: shader })
  const over = { srcFactor: 'one', dstFactor: 'one-minus-src-alpha' }
  const pipeline = await device.createRenderPipelineAsync({
    layout: 'auto',
    vertex: {
      module,
      entryPoint: 'vs',
      buffers: [{
        arrayStride: 32,
        stepMode: 'instance',
        attributes: [
          { shaderLocation: 0, offset: 0, format: 'float32x4' },
          { shaderLocation: 1, offset: 16, format: 'float32x4' },
        ],
      }],
    },
    fragment: {
      module,
      entryPoint: 'fs',
      targets: [{ format, blend: { color: over, alpha: over } }],
    },
    primitive: { topology: 'triangle-strip' },
  })
  const buffer = (size, usage) =>
    device.createBuffer({ size, usage: usage | GPUBufferUsage.COPY_DST })
  const vertices = buffer(strokes.byteLength, GPUBufferUsage.VERTEX)
  const viewport = buffer(16, GPUBufferUsage.UNIFORM)
  const bind = device.createBindGroup({
    layout: pipeline.getBindGroupLayout(0),
    entries: [{ binding: 0, resource: { buffer: viewport } }],
  })
  context.configure({ device, format, alphaMode: 'premultiplied' })
  const extra = await layers?.prepare(device, format, viewport)
  const cpu = surface
  let retired = false
  const fallback = () => {
    if (surface !== gpu || retired) return
    retired = true
    if (layers) layers.unavailable()
    else install(cpu, paper(cpu), 'canvas')
  }
  device.lost.then(fallback)
  device.onuncapturederror = fallback
  install(gpu, () => {
    const [width, height, top] = extra?.view() ?? [W, H, 0]
    device.queue.writeBuffer(viewport, 0, new Float32Array([width, height, 1 / dpr, top]))
    device.queue.writeBuffer(vertices, 0, strokes.buffer, 0, used * 32)
    const encoder = device.createCommandEncoder()
    const pass = encoder.beginRenderPass({
      colorAttachments: [{
        view: context.getCurrentTexture().createView(),
        loadOp: 'clear',
        storeOp: 'store',
        clearValue: extra ? [0.043, 0.071, 0.11, 1] : [0, 0, 0, 0],
      }],
    })
    if (extra) {
      pass.setScissorRect(
        0,
        Math.round(top * dpr),
        gpu.width,
        Math.min(Math.round(H * dpr), gpu.height - Math.round(top * dpr)),
      )
    }
    function draw(first, count) {
      if (!count) return
      pass.setPipeline(pipeline)
      pass.setBindGroup(0, bind)
      pass.setVertexBuffer(0, vertices)
      pass.draw(4, count, 0, first)
    }
    const behind = extra?.behind() ?? 0
    draw(0, behind)
    extra?.under(pass)
    draw(behind, used - behind)
    if (extra) {
      pass.setScissorRect(0, 0, gpu.width, gpu.height)
      extra.over(pass)
    }
    pass.end()
    device.queue.submit([encoder.finish()])
  }, 'webgpu')
}
