import { pathToFileURL } from 'node:url'
import { chromium } from '../../ops-bench/tests/browser.mjs'
const { open, send, read, until, navigate, errors, stop } = chromium(process.argv[2])
try {
  await open()
  await send('Emulation.setDeviceMetricsOverride', {
    width: 1280,
    height: 830,
    deviceScaleFactor: 2,
    mobile: false,
  })
  await send('Page.addScriptToEvaluateOnNewDocument', {
    source: `
 const raf = window.requestAnimationFrame.bind(window)
 window.cost=[]
 window.requestAnimationFrame = fn=>raf(time=>{
   const start=performance.now()
   fn(time)
   if(fn.name==='draw') window.cost.push([time,performance.now()-start])
 })`,
  })
  await navigate('Page.navigate', { url: pathToFileURL('target/lorien.html').href + '#relay' })
  const f = 'document.querySelector("iframe[title=Relay]")?.contentWindow'
  await until(f + '?.document.querySelector("main")?.dataset.renderer==="webgpu"')
  // The same iframe, at rest, gives the browser's available callback rate.
  const idle = await read(`(async w=>{
 const times=[]
 for(let i=0;i<31;i++)times.push(await new Promise(r=>w.requestAnimationFrame(r)))
 return (times.at(-1)-times[0])/30
 })(${f})`)
  console.log('Idle callback interval', idle)
  const runs = await read(`(async w=>{
 const d=w.document,stage=d.querySelector("main"),runs=[]
 for(let i=0;i<4;i++){
 w.cost.length=0
 for(const id of ["go-nova","go-signal","back","back"]){
 d.getElementById(id).click()
 do {await new Promise(r=>w.requestAnimationFrame(r))} while(stage.dataset.settled!=="true")
 }
 runs.push(w.cost.slice())
 }
 return runs
 })(${f})`)
  for (const samples of runs) {
    const times = samples.map((s) => s[1]).sort((a, b) => a - b)
    const gaps = samples.slice(1).map((s, i) => s[0] - samples[i][0]).sort((a, b) => a - b)
    const stats = (a) => [.5, .95, 1].map((q) => a[Math.ceil(q * a.length) - 1].toFixed(2))
    console.log(
      JSON.stringify({
        frames: times.length,
        elapsed: Math.round(samples.at(-1)[0] - samples[0][0]),
        draw: stats(times),
        interval: stats(gaps),
        over20: gaps.filter((n) => n > 20).length,
      }),
    )
  }
  if (errors.length) throw Error(errors.join())
} finally {
  stop()
}
