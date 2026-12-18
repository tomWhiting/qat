// Optional local adapter. Only the launcher starts a host. A page attaches
// to pinned socket generations and cannot choose a path or executable.
import {createServer} from 'node:http'
import {connect} from 'node:net'
import {randomBytes} from 'node:crypto'
import {readFileSync, lstatSync} from 'node:fs'
import {relative,isAbsolute} from 'node:path'
import {promisify} from 'node:util'
import {execFile,execFileSync, spawn} from 'node:child_process'
import {once} from 'node:events'
import {fileURLToPath} from 'node:url'

const [exe, ...args] = process.argv.slice(2)
const demo = args[0] === '--demo'
if (demo) args.shift()
const web = args.includes('--web'), print = args.includes('--url')
const slots = args.filter(a => /^[1-9]\d{0,2}$/.test(a))
if (!exe || slots.length > 1 || +slots[0] > 128 || args.length !== slots.length + +web + +print || (web && print))
  throw Error('Usage: roost gui [1..128] [--web|--url]')
const slot = Number(slots[0] || 1)
const files = new Map()
for (const name of ['index.html','app.mjs','surface.mjs','text.mjs','client.mjs','surface.css','app.css','lexer.wasm','icons.mjs']) {
  const mime = {html:'text/html', css:'text/css', mjs:'text/javascript', wasm:'application/wasm'}[name.split('.')[1]]
  files.set(name==='index.html'?'/':'/'+name, [mime,readFileSync(new URL(name,import.meta.url))])
}
const launcher=process.cwd()
const routes=new Map()
const cli=promisify(execFile)
const harness=name=>name==='codex'||name==='claude'
function stamp(path) {
  const stat=lstatSync(path,{bigint:true})
  if(!stat.isSocket()||stat.uid!==BigInt(process.getuid())) throw Error('Host unavailable')
  return [stat.dev,stat.ino,stat.ctimeNs,stat.birthtimeNs].join(':')
}
// Never rebind a context, even when a replacement socket has the same path.
function pin({path,cwd,stamp:expected}) {
  if(!isAbsolute(path)||!isAbsolute(cwd))throw Error('Expected an absolute host path')
  const shorter=relative(launcher,path)
  if(Buffer.byteLength(shorter)<Buffer.byteLength(path))path=shorter
  if(Buffer.byteLength(path)>103)throw Error('Socket path too long')
  const generation=stamp(path)
  // The CLI stamps device, inode and ctime. Keep birthtime locally as well.
  if(generation.slice(0,generation.lastIndexOf(':'))!==expected)throw Error('Host changed')
  for(const entry of routes.values())if(entry.generation===generation)return entry
  if(routes.size>=256)throw Error('Host limit reached. Reopen Roost.')
  const entry={context:randomBytes(16).toString('hex'),path,cwd,generation}
  routes.set(entry.context,entry)
  return entry
}
// Let the CLI select the endpoint. Confirm its process before creating a slot.
async function launchHost() {
  const args=demo?['--demo','start','--json']:['start','--json']
  const host=JSON.parse(execFileSync(exe,args,{encoding:'utf8',stdio:['ignore','pipe','inherit'],timeout:15000}))
  if(host.cwd!==launcher||!Number.isSafeInteger(host.pid)||host.pid<1)throw Error('Unexpected launch host')
  const entry=pin(host)
  const reply=await request('start',0,'',entry)
  if(!reply.startsWith('host '+host.pid+' '))throw Error('Host changed. Reopen Roost.')
  return entry
}
const home=await launchHost()
function verify(entry) {
  if(stamp(entry.path)!==entry.generation)throw Error('Host changed. Reopen Roost.')
}
async function open(entry) {
  verify(entry)
  const s=connect(entry.path)
  s.setTimeout(10000,()=>s.destroy(Error('No reply from host')))
  try {
    await once(s,'connect')
    verify(entry)
    return s
  }catch(e){s.destroy();throw e}
}
const writable=host=>harness(host.provider)&&!host.slots.some(r=>['following','ended'].includes(r.state))
async function discover(args) {
  verify(home)
  const {stdout}=await cli(exe,args,{timeout:13000,maxBuffer:8*1024*1024})
  verify(home)
  return JSON.parse(stdout)
}
async function route(name) {
  const host=await discover(['route',name])
  if(host.provider!==name||host.cwd!==launcher||!writable(host))throw Error('Unexpected project host')
  const entry=pin(host)
  const actual=JSON.parse(await request('list',0,'--json',entry))
  if(actual.provider!==name||!writable(actual))throw Error('Host changed')
  entry.provider=name
  return {context:entry.context,slot:Number(await request('new',0,'',entry))}
}
async function device() {
  const {hosts}=await discover(['device'])
  const rows=[]
  for(const host of hosts){
    if(!writable(host))continue
    let entry
    try{entry=pin(host)}catch{continue}
    if(entry.provider&&entry.provider!==host.provider)continue
    entry.provider=host.provider
    rows.push({context:entry.context,cwd:entry.cwd,provider:entry.provider,slots:host.slots})
  }
  return {hosts:rows}
}
function write(s, text) {
  const packet=Buffer.allocUnsafe(4+Buffer.byteLength(text))
  packet.writeUInt32BE(packet.length-4)
  packet.write(text,4)
  s.write(packet)
}

// Decode consecutive frames even when a wakeup shares a read with a reply.
async function* frames(s) {
  let head=Buffer.alloc(4), frame=head, offset=0
  for await (let part of s) {
    while(part.length) {
      const n=part.copy(frame,offset)
      part=part.subarray(n)
      offset+=n
      if(offset!==frame.length) break
      offset=0
      if(frame===head) {
        const length=head.readUInt32BE()
        if(length>2*1024*1024) throw Error('View exceeds host limit')
        if(length===0) yield null
        else frame=Buffer.allocUnsafe(length)
      } else {
        const text=frame.toString()
        frame=head
        if(text.startsWith('!')) throw Error(text.slice(1,513))
        yield text
      }
    }
  }
  throw Error('Host disconnected')
}

async function request(op,n=0,body='',entry=home) {
  const s=await open(entry)
  try {
    write(s,op+'\t'+n+'\t'+body)
    for await(const text of frames(s)) if(text!==null) return text
  } finally { s.destroy() }
}
function decode(text,slot,context) {
  const parts=text.split('\0')
  const [rev,first,dropped,pending,offline,version]=parts.shift().split('\t')
  if(version!=='2'||!/^\d+$/.test(rev)) throw Error('This host needs a newer view protocol')
  const separator=parts.indexOf('')
  if(separator<slot) throw Error('Unknown conversation')
  const roster=parts.slice(0,separator).map((row,i)=>{
    const [state,thread,model,title,usage,agent,revision,queued]=row.split('\t')
    return {slot:i+1,state,thread,model,title,usage,agent,revision,queued:+queued}
  })
  const items=parts.slice(separator+1).filter(Boolean).map(row=>{
    const [observed,key,kind,turn,id,...rest]=row.split('\t')
    return {observed:+observed,key,kind,turn,id,text:rest.join('\t')}
  })
  return {context,roster,slot,rev,first,dropped:dropped==='true',pending:+pending,offline,items}
}
async function watch(n,res,entry) {
  const s=await open(entry)
  if(res.destroyed){s.destroy();return}
  res.once('close',()=>s.destroy())
  let rev='0', first=true
  const ask=()=>{s.setTimeout(10000);write(s,'view\t'+n+'\t'+rev+'/2')}
  try {
    ask()
    for await(const text of frames(s)) {
      if(text===null) { ask(); continue }
      s.setTimeout(0)
      const batch=decode(text,n,entry.context)
      if(first){
        Object.assign(batch,{provider:entry.provider,cwd:entry.cwd,launcher:canRoute?launcher:null})
        first=false
      }
      rev=batch.rev
      if(!res.write(JSON.stringify(batch)+'\n')) {
        const signal=AbortSignal.timeout(10000)
        await once(res,'drain',{signal})
      }
    }
  } finally { s.destroy() }
}
const session=randomBytes(32).toString('hex')
const commands=new Set(['watch','send','queue','new','interrupt','sessions','resume','route','device','switch'])
let origin, clients=0
const server=createServer(async(req,res)=>{
  res.setHeader('Cache-Control','no-store')
  res.setHeader('Referrer-Policy','no-referrer')
  res.setHeader('X-Content-Type-Options','nosniff')
  res.setHeader('Content-Security-Policy',"default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'")
  const fail=code=>{res.writeHead(code);res.end()}
  if(req.headers.host!==origin.slice(7)) return fail(403)
  if(req.method==='GET') {
    const file=files.get(req.url)
    if(!file) return fail(404)
    res.writeHead(200,{'Content-Type':file[0]})
    return res.end(file[1])
  }
  if(req.method!=='POST'||req.url!=='/room'||req.headers.origin!==origin||
     req.headers.authorization!=='Bearer '+session) return fail(403)
  if(clients>=32) return fail(503)
  clients++
  res.once('close',()=>clients--)
  try {
    let length=0, data=[]
    for await(const bytes of req) {
      if((length+=bytes.length)>800000) return fail(413)
      data.push(bytes)
    }
    const {op,n,body='',context='',...extra}=JSON.parse(Buffer.concat(data).toString())
    const entry=context===''?home:routes.get(context)
    if(!entry||Object.keys(extra).length)return fail(400)
    if(!commands.has(op)||!Number.isInteger(n)||n<1||n>128||typeof body!=='string'||
      Buffer.byteLength(body)>131072||body.includes('\0')||(!['send','queue','sessions','resume','route'].includes(op)&&body)) return fail(400)
    res.setHeader('Content-Type','application/x-ndjson')
    if(op==='route'||op==='device'){
      if(!canRoute)return fail(403)
      if(op==='route'&&!harness(body))return fail(400)
      verify(entry)
      const result=op==='route'?await route(body):await device()
      return res.end(JSON.stringify(result))
    }
    if(op==='switch'){
      if(!canRoute)return fail(403)
      const latest=JSON.parse(await request('list',0,'--json',entry))
      if(!writable(latest)||latest.provider!==entry.provider||latest.slots[n-1]?.slot!==n)
        throw Error('Session unavailable')
      return res.end(JSON.stringify({slot:n}))
    }
    if(op==='watch') return await watch(n,res,entry)
    if(op==='sessions')return res.end(await request(op,0,body,entry))
    if(op==='resume'&&!/^[a-zA-Z0-9-]{1,128}$/.test(body))return fail(400)
    const reply=await request(op==='resume'?'open':op,n,body,entry)
    res.end(JSON.stringify({slot:Number(reply)}))
  } catch(e) {
    if(!res.destroyed) res.end(JSON.stringify({error:e.message})+'\n')
  }
})
server.maxConnections=48
server.requestTimeout=15000
server.headersTimeout=10000
await request('ensure')
const canRoute=await request('list',0,'--json').then(text=>{
  const host=JSON.parse(text)
  if(slot>host.slots.length) throw Error('No such slot')
  home.provider=host.provider
  return !demo&&writable(host)
})
server.listen(0,'127.0.0.1')
await once(server,'listening')
origin='http://127.0.0.1:'+server.address().port
const url=origin+'/#'+slot+'.'+session
if(print) console.log(url)
else if(web||process.platform!=='darwin') {
  execFileSync(process.platform==='darwin'?'/usr/bin/open':'xdg-open',[url])
  console.log('Roost is open in the browser. Ctrl-C closes this adapter.')
} else {
  const child=spawn(fileURLToPath(new URL('RoostWindow',import.meta.url)),[],{stdio:['pipe','inherit','inherit']})
  child.stdin.end(url+'\n')
  const [code]=await once(child,'exit')
  server.closeAllConnections()
  server.close()
  process.exitCode=code??1
}
