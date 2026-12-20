// bun research/dictation-admission.mjs [path to kks-recent]
// Feed generated PCM through the Mac-output pipe. This never requests a device.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { writeFileSync, openSync, closeSync, mkdtempSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { once } from 'node:events'

const overrunTest = process.argv[2] === '--overrun-test'
const wordTest = process.argv[2] === '--word-test'
const helper = process.argv[2] ?? join(homedir(), 'Applications/KKS Dictate.app/Contents/Helpers/kks-recent')
const missing = 'Missing or ambiguous selected transcript'
async function exercise(refusals, failures = 0, recovery = false, cause = missing) {
  let attempts = 0, first, bytes = 0
  const pcm = [[], []]
  const server = Bun.serve({
    hostname: '127.0.0.1', port: 0,
    fetch(req, server) {
      if (server.upgrade(req, { data: { attempt: ++attempts, started: false } })) return
      return new Response('Upgrade required', { status: 400 })
    },
    websocket: {
      open(ws) {
        ws.send(JSON.stringify({ type:'session.created', session:{ audio:{ input:{
          format:{ type:'audio/pcm', rate:24000 }, turn_detection:null, transcription:{ model:'test' },
        } } } }))
      },
      message(ws, line) {
        const e = JSON.parse(line)
        const send = (type, fields) => ws.send(JSON.stringify({type, item_id:'take', ...fields}))
        if (e.type === 'session.update') send('session.updated', { session:e.session })
        if (e.type === 'voicecore.capabilities') send(e.type, {channels:['text','words','activity','sounds'].map(channel=>({channel}))})
        if (e.type === 'voicecore.subscribe') {
          if (overrunTest && ws.data.attempt === 2) assert.deepEqual(e.channels,['text'])
          if (wordTest) assert.deepEqual(e.channels, ['text','words'])
          send('voicecore.subscribed', { channels:e.channels })
        }
        if (e.type === 'input_audio_buffer.append') {
          if (!ws.data.started) {
            ws.data.started = true
            if (wordTest) {
              send('measurement', {channel:'words',start:0,end:1600,sequence:0,sample_rate:16000,
                data:[{text:'Ferry',start:160,end:1440,estimated:false}]})
              send('voicecore.draft', { transcript:'Ferry' })
              send('voicecore.draft', { transcript:'Ferry at noon' })
            }
            first ??= e.audio
            assert.equal(e.audio, first)
            if (ws.data.attempt <= refusals) send('error', {error:{message:'private admission refused'}})
          }
          if (ws.data.attempt > refusals) {
            bytes += Buffer.from(e.audio,'base64').length
            if (failures || overrunTest) pcm[ws.data.attempt - 1].push(e.audio)
            if (overrunTest && ws.data.attempt === 1 && pcm[0].length === 2) {
              send('voicecore.draft', {transcript:'Ferry at noon'})
              send('error', {error:{message:'audio overrun, recording incomplete',type:'server_error'}})
            }
          }
        }
        if (e.type === 'input_audio_buffer.commit' && ws.data.attempt > refusals) {
          send('input_audio_buffer.committed')
          if (ws.data.attempt <= failures) {
            send('voicecore.draft', {transcript:ws.data.attempt === 1 ? 'Ferry at noon' : 'Ferry'})
            send('error', { error:{type:'server_error',message:cause} })
            return
          }
          send('conversation.item.input_audio_transcription.completed', { transcript:wordTest ? 'Ferry at noon.' : 'Ferry' })
        }
      },
    },
  })
  try {
    const env = { ...process.env, KKS_DICTATION:'local', KKS_VOICE_PORT:String(server.port) }
    delete env.KKS_CONSENTED_VOICES
    delete env.KKS_VOICE_TOKEN
    delete env.KKS_GATE
    if (overrunTest) {
      Object.assign(env,{KKS_OVERRUN_FIXTURE:'1',KKS_TAKE_AUDIO:'1',KKS_VOICE_CHANNELS:'text words activity'})
      const p = spawn('cargo', ['test','--offline','--locked','--release','--bin','kks-recent',
        'desktop::replay::live_overrun','--','--ignored','--exact'],
        {cwd:'kks-reader/recent',env,stdio:'inherit',timeout:90000})
      assert.equal((await once(p,'exit'))[0],0)
      assert.equal(attempts,2)
      assert.deepEqual(pcm[1].slice(0,pcm[0].length),pcm[0])
      assert.equal(pcm[1].reduce((n,block)=>n+Buffer.from(block,'base64').length,0),72000)
      console.log('Foreground replay kept the same prefix, recovered all 15 blocks, one final')
      return
    }
    if (wordTest) {
      // A word test must ignore the recording and speaker settings.
      Object.assign(env, { KKS_WORD_FIXTURE:'1', KKS_TAKE_AUDIO:'1',
        KKS_CONSENTED_VOICES:'missing', KKS_VOICE_CHANNELS:'text speakers' })
      const p = spawn('cargo', ['test','--offline','--locked','--release','--bin','kks-recent',
        'desktop::replay::word_test','--','--ignored','--exact'],
        { cwd:'kks-reader/recent', env, stdio:'inherit', timeout:90000 })
      assert.equal((await once(p,'exit'))[0],0)
      assert.equal(attempts,1)
      assert.ok(bytes > 0)
      return
    }
    if (recovery) {
      const dir = mkdtempSync('kks-reader/target/measure/recording-')
      const file = dir + '/fixture.pcm'
      const data = Buffer.alloc(8+19200)
      data.write('KKS1')
      data.writeInt32LE(15,4)
      for (let i=8;i<data.length;i+=2) data.writeInt16LE(i-9600,i)
      writeFileSync(file,data,{mode:0o600})
      const fd=openSync(file,'r')
      env.KKS_VOICE_CHANNELS='text'
      const p=spawn(helper,['--desktop-recover'],{env,stdio:[fd,'pipe','pipe'],timeout:13000})
      closeSync(fd)
      const exit=once(p,'exit')
      const events=[]
      for await(const line of createInterface({input:p.stdout})) events.push(JSON.parse(line))
      assert.equal((await exit)[0],0)
      assert.equal(events.length,1)
      assert.equal(events[0].kind,'final')
      assert.equal(events[0].text,'Ferry')
      assert.equal(attempts,1)
      assert.equal(bytes,28800)
      console.log('Saved audio retry returned one transcript from',bytes,'wire bytes')
      return
    }
    const p = spawn(helper, ['--desktop-worker'], {env,timeout:13000})
    const exit = once(p, 'exit')
    p.stdin.write('a')
    const events = []
    for await (const line of createInterface({input:p.stdout})) {
      const event = JSON.parse(line)
      events.push(event)
      if (event.kind === 'device') {
        for (let i=0;i<6;i++) {
          const frame = Buffer.alloc(4+4800*4)
          frame.writeUInt32LE(4800)
          for(let j=0;j<4800;j++) frame.writeFloatLE((i+1)*0.02,4+j*4)
          p.stdin.write(frame)
        }
      }
      if (event.kind === 'listening') p.stdin.end(Buffer.alloc(4))
    }
    assert.equal((await exit)[0],0)
    const last = events.at(-1)
    console.log({refusals, failures, attempts, bytes, result:last.kind, message:last.text})
    assert.equal(events.filter(e=>e.kind==='device').length,1)
    if (failures) {
      assert.equal(events.find(e=>e.kind==='draft')?.text,'Ferry at noon')
      assert.equal(attempts,2)
      assert.ok(pcm[0].length > 0)
      assert.deepEqual(pcm[1],pcm[0])
      assert.equal(events.filter(e=>e.kind==='retry').length,1)
      assert.equal(last.kind, failures === 1 ? 'final' : 'error')
      assert.equal(last.text, failures === 1 ? 'Ferry' : cause)
      return
    }
    assert.equal(attempts,Math.min(6,refusals+1))
    if (refusals < 6) {
      assert.equal(last.kind,'final')
      assert.ok(bytes>=28790 && bytes<=28802)
      assert.equal(events.filter(e=>e.kind==='segment').length,1)
    } else {
      assert.equal(last.kind,'error')
      assert.match(last.text,/This Mac/)
    }
  } finally { server.stop(true) }
}
if (wordTest || overrunTest) {
  await exercise(0)
  process.exit(0)
}
await exercise(0,0,true)
for (const n of [1,2]) await exercise(0,n)
for (const reason of ['audio overrun, recording incomplete','private measurement audio overrun']) {
  for (const failures of [1,2]) await exercise(0,failures,false,reason)
}
for(const n of [1,6]) await exercise(n)
