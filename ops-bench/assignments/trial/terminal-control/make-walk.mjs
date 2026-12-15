import {readFileSync as read, writeFileSync as write} from 'node:fs'
import {join} from 'node:path'
import {execFileSync} from 'node:child_process'
const [d,lyx]=process.argv.slice(2)
if(!d || !lyx)throw Error('Usage: node make-walk.mjs OUTPUT_DIRECTORY LYX_CRATE')
const file=f=>read(join(d,f),'utf8')
const data=JSON.parse(file('Terminal assignments.html').split('<script type="application/json" id="data">')[1].split('</script>')[0])
const path=join(lyx,'src/harness/claude_code')
const excerpt=(f,i,j)=>read(join(path,f),'utf8').split('\n').slice(i-1,j).join('\n')
data.src['command.rs · 1–15, 74–155']=excerpt('command.rs',1,15)+'\n…\n'+excerpt('command.rs',74,155)
data.src['input.rs · 22–85']=excerpt('input.rs',22,85)
for(const a of data.list){
 const r=JSON.parse(a.receipt)
 const args=JSON.parse(a.flags)
 args[args.indexOf('--schema')+1]=execFileSync('jq',['-c','.schema'],{input:a.request,encoding:'utf8'}).trimEnd()
 a.argv=args
 a.stages=[]
 const transcript=JSON.parse(read(process.env.HOME+'/.lyx/sessions/'+r.label+'.json','utf8')).record
 for(const line of read(transcript,'utf8').split('\n')){
   if (!line)continue
   const z=JSON.parse(line)
   if(z.sessionId!==r.session||z.isSidechain)continue
   if(z.type==='user'&&typeof z.message?.content==='string'&&z.message.content===a.prompt) a.user=JSON.stringify(z.message)
   if(z.type==='assistant')for(const t of z.message.content)if(t.name==='StructuredOutput'&&t.type==='tool_use')a.stages.push({id:t.id,time:z.timestamp})
   if(z.type==='user'&&Array.isArray(z.message?.content))for(const t of z.message.content){
    const at=a.stages.find(s=>s.id===t.tool_use_id)
    if(at)at.status=t.is_error?'Error':t.content==='Structured output provided successfully'?'Accepted':'Result received'
   }
 }
 console.log(a.id,a.stages.map(t=>t.status).join(' '),!!a.user)
}
const payload=JSON.stringify(data).replaceAll('<','\\u003c')
const html=read(new URL('walk.template',import.meta.url),'utf8').replace('DATA_GOES_HERE',()=>payload)
write(join(d,'Assignment replay.html'),html,{mode:0o600,flag:'wx'})
