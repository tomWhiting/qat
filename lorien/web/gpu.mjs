// Relay uses one presentation texture. The shared stroke pipeline sits
// between a bounded triangle fill batch and a glyph batch in the same pass.
const program = `
struct V {
 @builtin(position) pos:vec4f,
 @location(0) uv:vec2f,
 @location(1) rgb:vec3f,
 @location(2) clip:vec4f,
 @location(3) screen:vec2f
}
@group(0) @binding(0) var<uniform> view:vec4f;
@group(0) @binding(1) var atlas:texture_2d<f32>;
@group(0) @binding(2) var linearFont:sampler;
@vertex fn vs(@builtin(vertex_index) n:u32,@location(0) bounds:vec4f,
               @location(1) ink:vec4f,@location(2) clip:vec4f)->V {
 let corner=vec2f(f32(n&1u),f32(n>>1u));
 let tile=select(vec2f(ink.w-32.*floor(ink.w/32.),floor(ink.w/32.)),vec2f(-2.),ink.w<0.);
 let xy=bounds.xy+corner*bounds.zw;
 let pos=xy/view.xy*vec2f(2.,-2.)+vec2f(-1.,1.);
 return V(vec4f(pos,0.,1.),(tile+corner)/32.,ink.xyz,clip,xy);
}
@fragment fn fs(i:V)->@location(0) vec4f {
 let u=dpdx(i.uv)*0.25;
 let v=dpdy(i.uv)*0.25;
 let tex=0.25*(textureSample(atlas,linearFont,i.uv-u-v).r+
 textureSample(atlas,linearFont,i.uv+u-v).r+
 textureSample(atlas,linearFont,i.uv-u+v).r+
 textureSample(atlas,linearFont,i.uv+u+v).r);
 if(any(i.screen<i.clip.xy)||any(i.screen>=i.clip.zw)){discard;}
 let alpha=select(min(1.,tex*1.18),1.,i.uv.x<0.);
 return vec4f(i.rgb*alpha,alpha);
}
struct Solid { @builtin(position) pos:vec4f, @location(0) rgb:vec3f }
@vertex fn ground(@location(0) p:vec2f,@location(1) rgb:vec3f)->Solid{
 return Solid(vec4f(p/view.xy*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.),rgb);
}
@fragment fn fill(i:Solid)->@location(0) vec4f { return vec4f(i.rgb,1.); }
`
const extra = '–—‘’“”…›←→↗↙□−•�'
const glyph = (letter, mono) => {
  const code = letter.codePointAt(0)
  return (mono ? 512 : 0) +
    (code < 496 ? code : 496 + (extra.includes(letter) ? extra.indexOf(letter) : 15))
}
const colour = (c) => [(c >> 16 & 255) / 255, (c >> 8 & 255) / 255, (c & 255) / 255]
const all = [0, 0, 1e6, 1e6]
export function layers(checked) {
  let origin, site, left, baseline
  const vertices = new Float32Array(3 * 261 * 3 * 5)
  const runs = new Float32Array(8192 * 12)
  let n = 0, m = 0, width, height, top, advance, behind = 0
  function begin(w, h, y) {
    n = m = behind = 0
    width = w
    height = h
    top = y
    site = null
    origin = checked?.begin(w, h, y)
    return origin
  }
  function locate(owner, x, y) {
    site = owner
    left = x
    baseline = y
  }
  function finish(strokes) {
    const counts = checked.finish(strokes, vertices, runs)
    n = counts[1]
    m = counts[2]
    behind = counts[3]
    return counts[0]
  }
  function region(x, y, points, c) {
    if (checked) throw Error('Relay needs an attached region')
    const rgb = colour(c)
    for (let j = 2; j < points.length; j += 2) {
      for (const [u, v] of [[x, y], [points[j - 2], points[j - 1]], [points[j], points[j + 1]]]) {
        vertices.set([u, v + top, ...rgb], n)
        n += 5
      }
    }
  }
  function rect(x, y, w, h, c, clip = all) {
    quad(x, y, w, h, c, -1, clip)
  }
  function quad(x, y, w, h, c, id, clip) {
    if (w <= 0 || h <= 0 || x + w < 0 || y + h < 0 || x >= width || y >= height) return
    if (checked) return checked.quad(site, x - left, y - baseline, w, h, c, id, clip)
    if (m === runs.length) throw Error('Visible glyph budget exceeded')
    runs[m] = x
    runs[m + 1] = y
    runs[m + 2] = w
    runs[m + 3] = h
    runs[m + 4] = (c >> 16 & 255) / 255
    runs[m + 5] = (c >> 8 & 255) / 255
    runs[m + 6] = (c & 255) / 255
    runs[m + 7] = id
    runs.set(clip, m + 8)
    m += 12
  }
  function text(str, x, y, size, c, centre = true, mono = false, clip = all, step = 0) {
    if (size < .05 || y < -size || y > height + size) return
    let pen = x
    if (centre) {
      for (const letter of str) pen -= (step || advance[glyph(letter, mono)] * size / 40) * .5
    }
    for (const letter of str) {
      let id = glyph(letter, mono)
      if (!advance[id]) id = 511
      if (letter !== ' ') quad(pen - size * .2, y - size * .8, size * 1.6, size * 1.6, c, id, clip)
      pen += step || advance[id] * size / 40
    }
  }
  async function prepare(device, format, view) {
    const packed = Uint8Array.from(atob('ATLAS'), (c) => c.charCodeAt(0))
    const bytes = await new Response(
      new Blob([packed]).stream().pipeThrough(new DecompressionStream('gzip')),
    ).arrayBuffer()
    if (bytes.byteLength !== 4198400) throw Error('Invalid glyph atlas')
    advance = new Float32Array(bytes, 0, 1024)
    const atlas = device.createTexture({
      size: [2048, 2048],
      format: 'r8unorm',
      usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST,
    })
    device.queue.writeTexture({ texture: atlas }, new Uint8Array(bytes, 4096), {
      bytesPerRow: 2048,
    }, [2048, 2048])
    const module = device.createShaderModule({ code: program })
    const over = { srcFactor: 'one', dstFactor: 'one-minus-src-alpha' }
    async function batch(data, fields, font) {
      const buffer = device.createBuffer({
        size: data.byteLength,
        usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.VERTEX,
      })
      let stride = 0
      const attributes = fields.map((width, shaderLocation) => {
        const offset = stride
        stride += 4 * width
        return { shaderLocation, offset, format: 'float32x' + width }
      })
      const pipeline = await device.createRenderPipelineAsync({
        label: font ? 'Lorien glyphs' : 'Lorien regions',
        layout: 'auto',
        vertex: {
          module,
          entryPoint: font ? 'vs' : 'ground',
          buffers: [{ attributes, arrayStride: stride, stepMode: font ? 'instance' : 'vertex' }],
        },
        fragment: {
          module,
          entryPoint: font ? 'fs' : 'fill',
          targets: [{ format, blend: { color: over, alpha: over } }],
        },
        primitive: { topology: font ? 'triangle-strip' : 'triangle-list' },
      })
      const entries = [{ binding: 0, resource: { buffer: view } }]
      if (font) {
        entries.push({ binding: 1, resource: atlas.createView() }, {
          binding: 2,
          resource: device.createSampler({ magFilter: 'linear', minFilter: 'linear' }),
        })
      }
      const bind = device.createBindGroup({ layout: pipeline.getBindGroupLayout(0), entries })
      return (pass, used) => {
        if (!used) return
        device.queue.writeBuffer(buffer, 0, data.buffer, 0, used * 4)
        pass.setPipeline(pipeline)
        pass.setVertexBuffer(0, buffer)
        pass.setBindGroup(0, bind)
        if (font) pass.draw(4, used / 12)
        else pass.draw(used / 5)
      }
    }
    const ground = await batch(vertices, [2, 3], false), words = await batch(runs, [4, 4, 4], true)
    return {
      view: () => [width, height, top],
      behind: () => behind,
      under: (pass) => ground(pass, n),
      over: (pass) => words(pass, m),
    }
  }
  return {
    begin,
    finish,
    locate,
    native(parent, x, y) {
      locate(checked.at(parent ?? origin, x, y - top), x, y)
    },
    prepare,
    region,
    text,
    rect,
    split(count) {
      if (checked) throw Error('Relay splits inside its checked drawing')
      behind = count
    },
  }
}

// The browser supplies native editing, hit testing and accessibility. Only
// positions and text cross this boundary. No DOM pixels are sampled.
export function lettering(gpu, stage, parts) {
  const active = document.activeElement
  const { text, rect } = gpu
  const field = stage.getBoundingClientRect()
  const inside = [0, field.top, innerWidth, field.bottom]
  const width = innerWidth
  const draw = (el, str = el.textContent, align = 'center') => {
    // Relay already measured its captions in the moving frame. Only
    // native editing, controls and the header need a browser layout read.
    if (el.mark) {
      const { x, y, z, c } = el.mark
      const size = Math.max(12, Math.min(14, 10 + width / 195)) + (el.className === 'name' ? 2 : 0)
      gpu.locate(el.mark.site, x, y + field.top)
      text(str, x, y + field.top, size * z, c, true, false, inside)
      return
    }
    if (!el.isConnected || el.classList.contains('landing') && el !== active) return
    const r = el.getBoundingClientRect()
    if (!r.width || r.bottom < 0 || r.top > innerHeight || r.right < 0 || r.left >= width) return
    const style = getComputedStyle(el)
    const [red, green, blue] = style.color.match(/\d+/g).map(Number)
    const c = red * 65536 + green * 256 + blue
    const centred = align === 'center'
    const x = r.left + (centred ? r.width / 2 : 0), y = r.top + r.height / 2
    if (stage.contains(el) && !el.owner) throw Error('Detached control ' + el.id)
    gpu.native(el.owner, x, y)
    const size = parseFloat(style.fontSize) * Math.min(1, r.height / Math.max(1, el.offsetHeight))
    if (el === active && el.matches(':focus-visible') && !el.matches('input,[data-station]')) {
      // The invisible pick area includes the station's caption. Mark
      // its sides, never the baseline running through the second line.
      if (el.classList.contains('landing')) {
        for (const side of [r.left, r.right - 2]) rect(side, y - 9, 2, 18, 0xffcc87, inside)
      } else rect(r.left, r.bottom - 2, r.width, 1.6, 0xffcc87)
    }
    if (el.classList.contains('entry') || el.classList.contains('record')) {
      const step = size * .60205
      const clip = [r.left, r.top, r.right, r.bottom]
      if (el.matches('input')) {
        const value = el.value || el.placeholder, start = r.left - el.scrollLeft
        const a = start + step * el.selectionStart, b = start + step * el.selectionEnd
        if (el === active && a !== b) rect(a, y - size * .66, b - a, size * 1.34, 0x305772, clip)
        text(value, start, y, size, el.value ? c : 0xa0b4ca, false, true, clip, step)
        if (el === active && a === b) {
          rect(Math.min(a, r.right - 2), y - size * .62, 1.45, size * 1.24, c, clip)
        }
      } else {
        const sel = getSelection()
        const range = sel.rangeCount && !sel.isCollapsed ? sel.getRangeAt(0) : null
        if (range && el.contains(range.commonAncestorContainer)) {
          for (const q of range.getClientRects()) {
            rect(q.left, q.top, q.width, q.height, 0x305772, clip)
          }
        }
        const chunk = document.createRange()
        for (const item of el.children) {
          const bounds = item.getBoundingClientRect()
          if (bounds.bottom < r.top || bounds.top > r.bottom) continue
          const node = item.firstChild
          if (!node) continue
          chunk.selectNodeContents(item)
          let j = 0
          for (const q of chunk.getClientRects()) {
            const count = Math.max(1, Math.round(q.width / (parseFloat(style.fontSize) * .60205)))
            text(
              node.data.slice(j, j + count),
              q.left,
              q.top + q.height * .5,
              size,
              c,
              false,
              true,
              clip,
              step,
            )
            j += count
          }
        }
      }
      return
    }
    if (el.dataset.reading) {
      text(el.dataset.reading, x, y + 10, 12, 0xc3d9eb)
      text(str, x, y - 9, size, c)
    } else {
      if (el.id === 'context') {
        const max = width < 620 ? Math.floor((width - 145) / (size * .52)) : 76
        if (str.length > max) str = '… ' + str.slice(-Math.max(1, max - 2))
      }
      const shift = gpu.shift && !stage.contains(el) && el.id !== 'back' && !el.dataset.reading
        ? gpu.shift
        : 0
      if (str) {
        text(
          str,
          x,
          y + shift * r.height,
          size,
          c,
          centred,
          false,
          shift ? [0, r.top, width, r.bottom] : stage.contains(el) ? inside : all,
        )
      }
      if (el.ariaPressed === 'true') rect(x - 18, y + size, 36, 1.6, c)
    }
  }
  for (const el of parts.values()) draw(el)
  for (const id of ['#back', '#context', 'h1', '#action', 'output', '#next']) {
    const el = document.querySelector(id)
    if (!el.inert) {
      draw(el, el.textContent, ['#context', 'h1', 'output'].includes(id) ? 'left' : 'center')
    }
  }
}
