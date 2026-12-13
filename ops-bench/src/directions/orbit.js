// Deterministic illustrative scene. No frame loop. Surface textures are
// independent of the measurements, generated once at a bounded resolution.
const globeCache = new Map()
function globe(type) {
  if (globeCache.has(type)) return globeCache.get(type)
  const size = type === 0 ? 640 : 256
  const surface = document.createElement('canvas')
  surface.width = surface.height = size
  const ctx = surface.getContext('2d')
  const img = ctx.createImageData(size, size)
  const colors = [[64,205,204],[163,153,243],[251,170,103]][type]
  const noise = (x,y) => {
    const hash=(a,b)=> {
      let n = Math.imul(a,374761393) + Math.imul(b,668265263)
      n = Math.imul(n ^ n>>>13,1274126177)
      return ((n ^ n>>>16)>>>0) / 4294967296
    }
    const i=Math.floor(x), j=Math.floor(y), u=x-i, v=y-j
    const a=u*u*(3-2*u), b=v*v*(3-2*v)
    return (hash(i,j)*(1-a)+hash(i+1,j)*a)*(1-b)+(hash(i,j+1)*(1-a)+hash(i+1,j+1)*a)*b
  }
  for (let y=0; y<size; y++) for (let x=0; x<size; x++) {
    const u=(x+.5)*2/size-1,v=(y+.5)*2/size-1
    const depth=1-u*u-v*v
    if(depth<0) continue
    const z=Math.sqrt(depth), edge=(1-z)**4
    const light=Math.max(0,(-u*.68-v*.69+z*.21))
    const a=u*2.7-v*.9+type*6, b=v*2.7+u*.9+z*.58
    let f=0
    for (let n=1;n<=64;n*=2) f+=noise(a*n,b*n)/n
    const land = f>1.07 ? .45+noise(a*48,b*48)*.55 : .035
    const cloud = Math.max(0,noise(a*3,b*6+f*2)-.5)
    const texture=type===0?land:Math.sin(b*18+f*9)*.13+f*.49
    const intensity=(.17+.81*light)*(.24+texture*.89)+edge*(.2+.74*light)
    const white=(light**2)*61 + cloud*95*light + 65*edge*light + 11*(noise(x,y)-.5)
    const at=(y*size+x)*4
    for(let c=0;c<3;c++) img.data[at+c]=[3,11,25][c]+white+colors[c]*intensity
    img.data[at+3]=Math.min(255,depth*size*92)
  }
  ctx.putImageData(img,0,0)
  globeCache.set(type,surface)
  return surface
}

function paintSky() {
  const canvas = document.querySelector('canvas')
  const w = canvas.clientWidth, h = canvas.clientHeight
  if (!w || !h) return
  const map = document.querySelector('.cosmos').clientWidth
  const d = Math.min(devicePixelRatio,2,2600/w,1900/h)
  canvas.width=Math.round(w*d)
  canvas.height=Math.round(h*d)
  const ctx=canvas.getContext('2d')
  ctx.scale(d,d)
  const night = canvas.closest('section').classList.contains('night')
  const ink = night?'186,222,249':'47,87,122'
  const col = alpha => 'rgba('+ink+','+alpha+')'
  const x=map*.48, y=h*.46, r=Math.min(map*.145,h*.158)
  const glow=(a,b,R,rgb,alpha)=>{
    const gradient=ctx.createRadialGradient(a,b,0,a,b,R)
    gradient.addColorStop(0,'rgba('+rgb+','+alpha+')')
    gradient.addColorStop(1,'rgba('+rgb+',0)')
    ctx.fillStyle=gradient
    ctx.fillRect(a-R,b-R,2*R,2*R)
  }
  glow(x,y,r*4.8,'29,127,153',.22)
  glow(map*.89,h*.39,r*3.8,'95,86,169',.13)
  let seed=43
  function random(){seed=(Math.imul(1664525,seed)+1013904223)>>>0;return seed/4294967296}
  function stroke(x1,y1,x2,y2) {
    ctx.beginPath();ctx.moveTo(x1,y1);ctx.lineTo(x2,y2);ctx.stroke()
  }
  for (let i=0;i<Math.min(w*h/650,2700);i++) {
    const a=random()*w,b=random()*h,t=random()**6
    ctx.fillStyle=col(.16+.64*t)
    ctx.fillRect(a,b,.65+t,.65+t)
    if(t>.95) {
      ctx.strokeStyle=col(.45)
      stroke(a-2,b+1,a+4,b+1);stroke(a+1,b-2,a+1,b+4)
    }
  }
  ctx.save()
  ctx.translate(x,y)
  ctx.rotate(-.35)
  ctx.lineWidth=.85
  for (let i=1; i<=6; i++) {
    ctx.strokeStyle=col((i===3||i===4) ? .45 : .19)
    ctx.setLineDash(i===2||i===5?[2,6]:[])
    ctx.beginPath()
    ctx.ellipse(0,0,r*(1+i*.67),r*(.6+i*.36),0,0,Math.PI*2)
    ctx.stroke()
  }
  ctx.setLineDash([])
  for(let i=0;i<120;i++) {
    ctx.rotate(Math.PI/60)
    ctx.strokeStyle=col(i%5 ? .25 : .65)
    stroke(r*1.18,0,r*(i%5?1.20:1.255),0)
  }
  ctx.restore()
  const moonX=map*.18, moonY=h*.425, outerX=map*.76, outerY=h*(w<=840 ? .18 : .28)
  ctx.strokeStyle=col(.44)
  ctx.setLineDash([3,6])
  stroke(x,y,moonX,moonY);stroke(x,y,outerX,outerY)
  ctx.setLineDash([])
  for(const [i,a,b,R,tint] of [[0,x,y,r,'69,233,235'],[1,moonX,moonY,r*.32,'168,134,238'],[2,outerX,outerY,r*.36,'231,151,95']]){
    const button = document.querySelectorAll('.cosmos button')[i]
    button.style.setProperty('--dx', (a-button.offsetLeft)+'px')
    button.style.setProperty('--dy', (b-button.offsetTop)+'px')
    button.style.setProperty('--diameter', (2*R)+'px')
    glow(a,b,R*1.46,tint,.46)
    ctx.drawImage(globe(i),a-R,b-R,R*2,R*2)
    ctx.strokeStyle=col(.42)
    ctx.beginPath();ctx.arc(a,b,R,0,2*Math.PI);ctx.stroke()
  }
  ctx.save()
  ctx.translate(x,y);ctx.rotate(-.35)
  ctx.strokeStyle='rgba(144,235,238,.20)'
  for(const radius of [.3,.65,.89]){
    ctx.beginPath();ctx.ellipse(0,0,r,r*radius,0,0,2*Math.PI);ctx.stroke()
    ctx.beginPath();ctx.ellipse(0,0,r*radius,r,0,0,2*Math.PI);ctx.stroke()
  }
  ctx.restore()
  const a=x+r*.62,b=y+r*.23
  ctx.strokeStyle=night?'#ffc599':'#9f3919'
  stroke(a,b,map*.65,b);stroke(map*.65,b,map*.65,h*.52)
  ctx.beginPath();ctx.arc(a,b,5,0,2*Math.PI);ctx.fillStyle='#ffbc75';ctx.fill()
  ctx.beginPath();ctx.arc(a,b,10,0,2*Math.PI);ctx.stroke()
}
