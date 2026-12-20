import {readFileSync,writeFileSync} from 'node:fs'
import assert from 'node:assert/strict'
import {fileURLToPath} from 'node:url'
process.chdir(fileURLToPath(new URL('.', import.meta.url)))
const read=file=>readFileSync(file,'utf8')
const snapshot=JSON.parse(read('shortcuts.json'))
// The repository copy illustrates shared prefixes without publishing local settings.
const personal=process.argv.includes('--personal')
if(!personal){
 const examples={
   startOnly:'F6',finishInsert:'F6 › F6',dictate:'F7',insertOnly:'F7 › I',
   pauseTake:'F8',resumeOnly:'F8 › R',finish:'F8 › S',drafts:'F9 › L',copyLast:'F9 › C',
   reader:'F10',read:'F11',play:'F12'
 }
 snapshot.bindings=snapshot.bindings.map(({id,name,contexts})=>({
    id,name,contexts,keys:examples[id]||'',origin:examples[id]?'Example':'Unassigned'
 }))
 snapshot.profiles=[
    {name:'Direct entry',kind:'Direct to field',reading:false,keys:'F9'},
    {name:'Clean up a draft',kind:'Floating dictation',reading:false,keys:''}
 ]
 snapshot.auto=false
 snapshot.seconds=5
 snapshot.example=true
 delete snapshot.date
}
const {bindings,profiles,...meta}=snapshot
const ids=new Map(bindings.map(x=>[x.id,x]))
const rows=[]
let group,tags,file
for(const line of read('actions.txt').trim().split('\n')){
 if(line.startsWith('# ')){[group,tags,file]=line.slice(2).split('|');continue}
 const [id,when,effect,terms]=line.split('|')
 assert(when&&effect&&terms,line)
 const built=ids.get(id)
 if(built)ids.delete(id)
 rows.push({group,tags,file,when,effect,terms,...(built||{id:'local'+rows.length,origin:'Panel or menu',keys:'',name:id})})
}
assert.deepEqual([...ids.keys()],[])
profiles.forEach((p,i)=>rows.push({id:'preset'+i,group:'Saved presets',origin:'Preset',name:p.name,keys:p.keys,tags:p.reading?'R':'D',terms:'preset',file:'ProfileShortcuts.swift',contexts:p.reading?bindings.find(x=>x.id==='read').contexts:['Idle'],when:p.reading?'Source available':'Idle',effect:'Start with the saved preset · '+p.kind+'.'}))
for(const r of rows){
 r.strokes=r.keys.split('›').map(s=>s.trim()).filter(Boolean)
 r.waits=rows.filter(b=>r.keys&&b.keys&&b.keys.split('›').length>r.strokes.length&&r.strokes.every((s,i)=>s===b.keys.split('›')[i].trim())&&r.contexts.some(k=>b.contexts.includes(k))).map(b=>b.id)
}
const json=JSON.stringify({rows,meta}).replaceAll('<','\\u003c')
writeFileSync(personal?'KKS Controls.html':'index.html',read('view.html').replace('/*SNAPSHOT*/',()=>json),{mode:0o600})
console.log(rows.length,rows.filter(r=>r.keys).length,rows.filter(r=>r.waits.length).map(r=>[r.id,r.waits]))
