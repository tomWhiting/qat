#!/usr/bin/env node
// Run from the checkout root. Real Koko and silent mpv, no live rewrite.
import assert from 'node:assert/strict'
import {spawn, spawnSync} from 'node:child_process'
import {once} from 'node:events'
import {appendFileSync, mkdirSync, mkdtempSync, readFileSync} from 'node:fs'
import {createInterface} from 'node:readline'
import {homedir} from 'node:os'
import {resolve} from 'node:path'

const sentences = ['We walked down to the harbour before the sun came up.', 'The last boat was blue.']
const base = process.env.READER_CUT_FIXTURE
if (base) {
  if (process.argv[2] === '-p') {
    readFileSync(0)
    appendFileSync(base+'/calls','rewrite\n')
    if (process.env.CUT !== 'empty') {
      for (const [i,text] of sentences.entries()) {
        const delta = {text:'<p from="'+(i+1)+'">'+text+'</p>'}
        console.log(JSON.stringify({event:{type:'content_block_delta',delta}}))
      }
      console.log(JSON.stringify({event:{type:'message_delta',delta:{stop_reason:'end_turn'}}}))
    }
    const line = '{"type":"result","subtype":"success","result":"'.padEnd(6799,'a')
    process.stdout.write(process.env.CUT === 'clean' ? line+'"}\n' : line)
  } else {
    appendFileSync(base+'/calls','speech\n')
    process.exitCode = spawnSync('koko', process.argv.slice(2), {stdio:'inherit'}).status ?? 1
  }
} else {
  const exe = process.argv[2] ?? resolve(homedir(), 'Applications/KKS Dictate.app/Contents/Helpers/kks-reader')
  const parent = resolve('kks-reader/target/measure')
  mkdirSync(parent,{recursive:true})
  for (const cut of ['tail','empty','clean']) {
    const dir = mkdtempSync(parent+'/cut-')
    const env = {...process.env, READER_CUT_FIXTURE:dir, CUT:cut, TMPDIR:dir,
      KKS_REWRITE_CMD:process.argv[1], KKS_KOKO_CMD:process.argv[1], KKS_SPEECH:'koko',
      KKS_MPV_ARGS:'--ao=null',KKS_PLAYER:'mpv'}
    const child = spawn(exe,['desktop-read','--mode','full','--retain'],{env,timeout:35000})
    const done = once(child,'exit')
    child.stdin.write(JSON.stringify(sentences.join('\n\n'))+'\n')
    let errors = '', idle = 0
    const said = [], passes = [new Set(), new Set()]
    child.stderr.on('data', chunk => {errors += chunk})
    for await (const line of createInterface({input:child.stdout})) {
      const event = JSON.parse(line)
      if (event.spoken) said.push(event.spoken)
      if (event.sentence != null) passes[idle].add(event.sentence)
      if (event.idle) {
        assert.equal(event.partial,cut !== 'clean')
        if (++idle === 1) child.stdin.write('seek 0\n')
        else child.stdin.end()
      }
    }
    const [code] = await done
    const calls = readFileSync(dir+'/calls','utf8').trim().split('\n')
    console.log({cut,code,errors,idle,said,passes:passes.map(s=>[...s]),calls})
    if (cut === 'empty') {
      assert.notEqual(code,0)
      assert.match(errors,/unterminated string at byte 6799/)
      assert.deepEqual(calls,['rewrite'])
      continue
    }
    assert.equal(code,0)
    assert.equal(idle,2)
    assert.deepEqual(said,sentences)
    for (const pass of passes) assert.deepEqual([...pass],[0,1])
    assert.deepEqual(calls,['rewrite','speech','speech'])
  }
}
