// Private Chrome instance driven only through its inherited pipes.
import {spawn} from 'node:child_process'
import {writeFileSync} from 'node:fs'
import {once} from 'node:events'

export async function browser(profile) {
  const exe=process.env.CHROME||'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
  const p=spawn(exe,['--headless','--remote-debugging-pipe','--user-data-dir='+profile,
    '--no-first-run','--disable-background-networking','--disable-component-update','--disable-extensions',
    '--disable-default-apps','--no-default-browser-check','--disable-sync','--disable-breakpad','about:blank'],
    {stdio:['ignore','ignore','ignore','pipe','pipe']})
  let serial=0, partial='', sessionId
  const pending=new Map(), exceptions=[]
  p.stdio[4].setEncoding('utf8')
  p.stdio[4].on('data',data=>{
    const parts=(partial+data).split('\0')
    partial=parts.pop()
    for(const part of parts) {
      const msg=JSON.parse(part)
      if(msg.method==='Page.javascriptDialogOpening'&&msg.params.type==='beforeunload') call('Page.handleJavaScriptDialog',{accept:true})
      if(msg.method==='Runtime.exceptionThrown')exceptions.push(msg.params.exceptionDetails.exception?.description)
      if(!pending.has(msg.id))continue
      const [resolve,reject,timer]=pending.get(msg.id)
      clearTimeout(timer);pending.delete(msg.id)
      if(msg.error)reject(Error(msg.error.message))
      else resolve(msg.result)
    }
  })
  const call=(method,params={})=>new Promise((resolve,reject)=>{
    const id=++serial
    pending.set(id,[resolve,reject,setTimeout(()=>reject(Error('Timeout '+method)),12000)])
    p.stdio[3].write(JSON.stringify({sessionId,id,method,params})+'\0')
  })
  const {targetId}=await call('Target.createTarget',{url:'about:blank'})
  sessionId=(await call('Target.attachToTarget',{targetId,flatten:true})).sessionId
  await call('Page.enable')
  await call('Runtime.enable')
  const evaluate=async expression=>{
    const result=await call('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true,userGesture:true})
    if(result.exceptionDetails)throw Error(result.exceptionDetails.exception?.description||result.exceptionDetails.text)
    return result.result.value
  }
  async function wait(expression) {
    const deadline=performance.now()+5500
    do {
      if(exceptions.length) throw Error(exceptions[0])
      if(await evaluate(expression))return
      await evaluate('new Promise(r=>requestAnimationFrame(()=>r(1)))')
    } while(performance.now()<deadline)
    throw Error('Missing '+expression+' · '+await evaluate('document.body.innerText.slice(-360)'))
  }
  return {call,evaluate,wait,exceptions,
    async size(width,height){await call('Emulation.setDeviceMetricsOverride',{width,height,deviceScaleFactor:1,mobile:false})},
    async load(url) {await call('Page.navigate',{url}); await wait('document.readyState==="complete"&&location.href!=="about:blank"')},
    async shot(path){const {data}=await call('Page.captureScreenshot',{format:'png'});writeFileSync(path,Buffer.from(data,'base64'))},
    async close(){if(p.exitCode==null&&!p.signalCode){const done=once(p,'exit');p.kill();const timer=setTimeout(()=>p.kill('SIGKILL'),2500);await done;clearTimeout(timer)}}
  }
}
