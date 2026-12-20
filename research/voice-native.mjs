// Run from the checkout with node research/voice-native.mjs after desktop/build.sh.
// Generated samples, private pipes, test-owned loopback listeners, silent playback.
import assert from 'node:assert/strict'
import {createServer} from 'node:http'
import {createHash} from 'node:crypto'
import {spawn} from 'node:child_process'
import {createInterface} from 'node:readline'
import {once} from 'node:events'
import {homedir} from 'node:os'
import {resolve} from 'node:path'
import {mkdirSync} from 'node:fs'

const helpers = resolve(homedir(), 'Applications/KKS Dictate.app/Contents/Helpers')
const work = resolve('kks-reader/target/measure/native-voice')
mkdirSync(work,{recursive:true})
let switches=0, refreshed=0, installs=0, checked=0, mouthChanges=0
const declaration={styles:['alpha'],voice:{name:'fixture-model',admission:{voice:'alpha'}}}
const server = createServer(async(req,res)=>{
  if(req.url==='/v1/downloads'){
    assert.equal(req.headers.authorization,'Bearer download-only')
    const item={id:'tiny.en',title:'Tiny',received_bytes:5000000000,total_bytes:5000000000,state:'present'}
    if(req.method==='POST'){
      const data=[]
      for await(const chunk of req)data.push(chunk)
      assert.deepEqual(JSON.parse(Buffer.concat(data)),{id:'tiny.en'})
      installs++
      checked=0
      if(installs===2){req.socket.destroy();return}
      res.statusCode=202
      return res.end(JSON.stringify({...item,state:'verifying'}))
    }
    if(installs===1) item.state=++checked===1?'verifying':'installed'
    if(installs===2) {item.state='failed';item.error='fixture mismatch'}
    return res.end(JSON.stringify({active:item.state==='verifying'?item.id:null,items:[item]}))
  }
  if(req.url==='/v1/realtime/metrics'){
    assert.equal(req.headers.authorization,'Bearer fixture')
    return res.end(JSON.stringify({items:{started:5},first_draft_ms:{count:0,p50:null},
      readers:{'custom-1':{outcomes:{skipped:2},work_ms:{count:2,p95:30}}}}))
  }
  if(!req.headers.authorization){
    if(req.url==='/v1/catalogue')return res.end(JSON.stringify([{id:'tiny.en',family:'words',title:'Tiny',artifact_bytes:5000000000}]))
    res.setHeader('Content-Type','application/json')
    if(req.url==='/health'){
      res.statusCode=503
      return res.end(JSON.stringify({reader:'unavailable',sessions:{active:0,capacity:1}}))
    }
    assert.equal(req.url,'/v1/models')
    const reply={live:'same',words:['same','custom'],details:[{id:'custom',catalogue_id:'tiny.en'}],signals:[{name:'emotion',kind:'Scores',enabled:switches===0}]}
    if(req.method==='POST'){
      const chunks=[]
      for await(const chunk of req)chunks.push(chunk)
      const body=JSON.parse(Buffer.concat(chunks))
      assert.deepEqual(body,{signal:'emotion',enabled:switches!==0})
      switches++
      if(switches===2){res.statusCode=409;return res.end('{"refused":"fixture busy"}')}
      if(switches===3){res.statusCode=501;return res.end('{}')}
      res.statusCode=202
      reply.loading='emotion'
    } else if(switches===2)refreshed++
    return res.end(JSON.stringify(reply))
  }
  assert.equal(req.headers.authorization,'Bearer fixture')
  if(req.url==='/v1/models' && req.method==='POST'){
    const chunks=[]
    for await(const chunk of req)chunks.push(chunk)
    const data=Buffer.concat(chunks)
    assert.equal(Number(req.headers['content-length']),data.length)
    assert.equal(req.headers['transfer-encoding'],undefined)
    assert.deepEqual(JSON.parse(data),declaration)
    mouthChanges++
    res.statusCode=202
    return res.end(JSON.stringify({live:'test',loading:'fixture-model',runtime:'cpu',outcome:'loading'}))
  }
  if(req.url==='/v1/models' && mouthChanges){
    return res.end(JSON.stringify({models:['fixture-model'],live:'fixture-model',runtime:'cpu',outcome:'live'}))
  }
  const out=JSON.stringify(req.url==='/v1/models' ? {models:['test'],live:'test',runtime:'cpu'} : {voices:['alpha','beta']})
  res.writeHead(200,{'Content-Length':Buffer.byteLength(out),'Content-Type':'application/json','Connection':'close'})
  res.end(out)
})
const input={format:{type:'audio/pcm',rate:24000},turn_detection:null,transcription:{model:'test'}}
const channels=['text','words','emotions','recognition','sounds'].map(channel=>({
  channel,available:true,subscribed:channel==='text',readers:[],requires_reader:false,
  unavailable:channel==='sounds'?'missing model':null
}))
const session={type:'transcription',audio:{input}}
let speechLinks=0, says=0, appends=0, attempts=0
let older=false, legacyAppends=0
server.on('upgrade',(req,socket)=>{
  assert.equal(req.headers.authorization,'Bearer fixture')
  const key=createHash('sha1').update(req.headers['sec-websocket-key']+'258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64')
  socket.write('HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: '+key+'\r\n\r\n')
  socket.on('error',err=>{if(err.code!=='ECONNRESET')throw err})
  function send(value) {
    const binary=Buffer.isBuffer(value), payload=binary?value:Buffer.from(JSON.stringify(value))
    const n=payload.length
    assert(n<65536)
    const head=[binary?130:129,...(n<126?[n]:[126,n>>8,n&255])]
    socket.write(Buffer.concat([Buffer.from(head),payload]))
  }
  const refusal={type:'error',error:{type:'invalid_request_error',message:'fixture decline'}}
  if(req.url==='/v1/stream')speechLinks++
  else {
    assert.equal(req.url,'/v1/realtime?intent=transcription&draft=replace')
    send({type:'session.created',session})
  }
  const item_id='sample'
  let sequence=0
  function message(m) {
    switch(m.type) {
      case 'say': {
        const id=++says
        assert.equal(m.id,id)
        assert.equal(m.speed,1.15)
        assert.equal(m.style,'alpha.8+beta.2')
        send({type:'begin',id,channels:1,sample_rate:24000,format:'f32le'})
        send(Buffer.alloc(24000))
        send({type:'word',id,word:m.text.match(/[a-z]+/i)[0],start_ms:0,end_ms:250})
        send({type:'spoken',id,bytes:24000,ms:250})
        return
      }
      case 'session.update':assert.deepEqual(m.session,session);send({type:'session.updated',session});return
      case 'voicecore.capabilities':send(older?refusal:{type:m.type,model:'test',reader:'ready',channels});return
      case 'voicecore.subscribe':
        if(older){
          if(m.channels.length>1){send(refusal);return}
          send({type:'voicecore.subscribed',channels:['text']})
          return
        }
        attempts++
        if (attempts===2){
          assert(appends>0)
          assert.deepEqual(m.channels,['text','emotions'])
          send({type:'voicecore.draft',item_id,transcript:'still here'})
          send(refusal)
        } else {
          assert.deepEqual(m.channels,attempts===1?['text','words']:['text'])
          send({type:'voicecore.subscribed',channels:m.channels})
        }
        return
      case 'input_audio_buffer.append':
        if(older) {legacyAppends++;return}
        if(++appends===1) {
          send({type:'measurement',channel:'text',item_id,start:0,end:1,sample_rate:16000,sequence:sequence++,data:'duplicate'})
          assert(Buffer.from(m.audio,'base64').length<=1920)
          send({type:'voicecore.measurement_unavailable',item_id,reader:'emotion',status:'skipped',start:0,end:1,sample_rate:16000,event_id:'evt_2'})
          send({type:'measurement',channel:'words',item_id,start:0,end:1,sample_rate:16000,sequence:sequence++,data:[]})
          send({type:'voicecore.draft',item_id,transcript:'hello'})
        }
        return
      case 'input_audio_buffer.commit':
        send({type:'input_audio_buffer.committed',item_id})
        send({type:'conversation.item.input_audio_transcription.completed',item_id,transcript:'final words'})
        return
      default:throw Error(m.type)
    }
  }
  let rest=Buffer.alloc(0)
  socket.on('data',chunk=>{
    rest=Buffer.concat([rest,chunk])
    while(rest.length>=6){
      const opcode=rest[0]&15
      if(opcode===8){socket.end(Buffer.from([136,0]));return}
      assert.equal(opcode,1)
      let n=rest[1]&127, at=2
      if(n===126){n=rest.readUInt16BE(2);at=4}
      if(rest.length<at+4+n)return
      const data=rest.subarray(at+4,at+4+n)
      for(let i=0;i<n;i++)data[i]^=rest[at+i%4]
      rest=rest.subarray(at+4+n)
      message(JSON.parse(data.toString()))
    }
  })
})
server.listen(0,'127.0.0.1')
await once(server,'listening')
const port=String(server.address().port)
const env={PATH:process.env.PATH,HOME:work,TMPDIR:work,XDG_CONFIG_HOME:work,KKS_DICTATION:'local',
  [`KKS_MOUTH_PROFILES_${port}`]:JSON.stringify([declaration]),KKS_VOICE_TOKEN:'fixture',KKS_VOICE_DOWNLOAD_TOKEN:'download-only',KKS_MOUTH_TOKEN:'fixture',KKS_VOICE_PORT:port,KKS_MOUTH_PORT:port,
  KKS_VOICE:'alpha.8+beta.2',KKS_SPEED:'1.15',KKS_SPEECH:'voicecore',KKS_MPV_ARGS:'--ao=null',
  KKS_VOICE_CHANNELS:'words sounds recognition'}
async function run(name,args,begin,event){
  const p=spawn(resolve(helpers,name),args,{env,timeout:15000,stdio:['pipe','pipe','inherit']})
  const done=once(p,'close')
  begin(p.stdin)
  for await(const line of createInterface({input:p.stdout}))event(JSON.parse(line),p.stdin)
  assert.deepEqual(await done,[0,null])
}
try {
  await run('kks-voice-reader',['mouth-voices',port],s=>s.end(),m=>assert.deepEqual(m.voices,['alpha','beta']))
  await run('kks-recent',['--voice-capabilities','local'],s=>s.end(),m=>assert.equal(m.info.channels.length,5))
  assert.equal(attempts,0)
  assert.equal(appends,0)
  console.log('Authenticated voice and channel discovery, no capture')
  let final=false, sawDraft=false, sawWords=false, sawGap=false
  function choose(s,names){
    const bytes=Buffer.from(names)
    s.write(Buffer.concat([Buffer.from([255,255,255,255,bytes.length,0]),bytes]))
  }
  await run('kks-recent',['--desktop-worker'],s=>s.write('a'),(m,s)=>{
    if(m.kind==='error')throw Error(m.text)
    if(m.kind==='device') {
      assert.equal(m.text,'Mac audio')
      const block=Buffer.alloc(4+4800*4)
      block.writeUInt32LE(4800)
      for(let i=0;i<4;i++)s.write(block)
    }
    if(m.kind==='signal'){
      if(m.original==='unavailable'){assert.equal(JSON.parse(m.text).reader,'emotion');sawGap=true;return}
      assert.equal(m.original,'words')
      assert.equal(JSON.parse(m.text).sequence,1)
      sawWords=true
    }
    if(m.kind==='draft'){
      if(m.text==='hello')choose(s,'emotions sounds recognition')
      else {assert.equal(m.text,'still here');sawDraft=true}
    }
    if(m.kind==='channels'){
      const status=JSON.parse(m.text)
      if(status.reason){
        assert.equal(status.reason,'fixture decline')
        assert.deepEqual(status.confirmed,['text','words'])
        choose(s,'text')
      } else if(attempts===3){
        assert.deepEqual(status.confirmed,['text'])
        s.write(Buffer.alloc(4))
      }
    }
    if(m.kind==='final') {assert.equal(m.text,'final words'); final=true}
  })
  assert(final && sawDraft && sawWords && sawGap && attempts===3)
  console.log('Unavailable and unconsented signals excluded, refusal retained words, next change accepted, one final')
  older=true
  await run('kks-recent',['--voice-capabilities','local'],s=>s.end(),m=>assert.equal(m.info,null))
  final=false
  await run('kks-recent',['--desktop-worker'],s=>s.write('a'),(m,s)=>{
    if(m.kind==='error')throw Error(m.text)
    if(m.kind==='channels')assert.deepEqual(JSON.parse(m.text).confirmed,['text'])
    if(m.kind==='device'){
      const block=Buffer.alloc(4+4800*4)
      block.writeUInt32LE(4800)
      for(let i=0;i<4;i++)s.write(block)
    }
    if(m.kind==='listening')s.write(Buffer.alloc(4))
    if(m.kind==='final'){assert.equal(m.text,'final words');final=true}
  })
  assert(legacyAppends>0 && final)
  console.log('Legacy discovery and optional subscription refused, text still completed')
  if(process.argv.includes('--controls')){
    const child=spawn(resolve('kks-reader/target/measure/voice-control'),[port],{env,stdio:'inherit',timeout:20000})
    assert.deepEqual(await once(child,'close'),[0,null])
    assert.equal(mouthChanges,1)
    assert.equal(installs,2)
    assert.equal(switches,3)
    assert.equal(refreshed,1)
  }
  let played=false
  await run('kks-voice-reader',['desktop-read','--mode','direct'],s=>s.write(JSON.stringify('Alpha.\n\nBeta.')+'\n'),m=>{
    if(m.length>0)played=true
  })
  assert.equal(speechLinks,1)
  assert.equal(says,2)
  assert(played)
  console.log('One Mouth socket, two sentences, blend and speed, timed playback through silent mpv')
} finally {server.close()}
