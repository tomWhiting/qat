import {readFileSync as read,writeFileSync as write,existsSync,statSync} from 'node:fs'
import {join,resolve} from 'node:path'
import {createHash} from 'node:crypto'
const [input,out]=process.argv.slice(2)
if(!input || !out)throw Error('Usage: node build-report.mjs RUN_DIRECTORY OUTPUT_DIRECTORY')
const root=resolve(input)+'/',home=process.env.HOME
const get=p=>read(p,'utf8'), from=p=>get(join(root,p)), json=JSON.parse
const queue=[
['investigation','Investigation'],['spec','Specification'],['design','Design'],['design-intent','Design review','design/review'],['plan','Plan'],['plan-review','Plan review','plan/review'],
['library','Terminal library'],['input','Input decoder'],['reader','Reader integration'],['consumer','Independent caller'],['record','Documentation'],['code-review','Code review'],['doc-correction','Docs correction'],['reader-fix','Reader correction'],['integration-fix','Integration lint']
]
const list=[]
for(const [id,title,stage=id+'/work'] of queue){
 if(!existsSync(join(root,stage,'run.json')))continue
 const load=name=>from(stage+'/'+name)
 const receipt=load('run.json'), r=json(receipt),original=from(id+'.json'),bound=load('task.json'),request=load('request.json'),req=json(request),inputSchema=load('input.schema.json'),schema=load('output.schema.json')
 const log=load('lyx.log').split('\n').filter(s=>/^lyx: (config dir|setting sources|auth:)/.test(s)).join('\n')
 const a={id,title,stage,receipt,original,bound,request,inputSchema,schema,log,raw:'',output:'',returned:'',result:'',model:'',prompt:req.prompt,observed:false}
 if(r.status==='returned'){
   a.returned=load('lyx.json');a.result=load('result.json')
   const record=json(get(join(home,'.lyx/sessions/'+r.label+'.json'))).record
   let block
   for (const line of get(record).split('\n')){
     if(!line)continue
     const event=json(line)
     if(event.sessionId!==r.session||event.isSidechain)continue
     if(!a.observed&&event.type==='user'&&typeof event.message?.content==='string'){
       a.prompt=event.message.content;a.mode=event.permissionMode;a.observed=true
     }
     if(event.type!=='assistant')continue
     const m=event.message
     const t=m.content.find(x=>x.type==='tool_use'&&x.name==='StructuredOutput')
     if(!t)continue
     a.model=m.model; a.effort=event.effort;a.version=event.version;a.entry=event.entrypoint;a.requested=event.requestedModel
     a.messageID=m.id;a.finish=event.timestamp
     a.output=JSON.stringify(t.input,null,2)
     const marker='"input":'
     const begin=line.indexOf(marker,line.indexOf('"name":"StructuredOutput"'))+marker.length
     const candidate=line.slice(begin,begin+JSON.stringify(t.input).length)
     a.raw=candidate===JSON.stringify(t.input)?candidate:''
     a.block=JSON.stringify(t,null,2)
   }
 }
 const cmd=['lyx','dispatch','--headless','--as',r.label,'--cwd',r.cwd,'--prompt',req.prompt.replace(/\n+$/,''),'--schema',JSON.stringify(req.schema)]
 if(r.requested_model)cmd.push('--model',r.requested_model)
 cmd.push(r.profile)
 if(r.auto)cmd.push('--permission-mode','auto')
 a.flags=JSON.stringify(cmd,null,2)
 a.prefix=req.prompt.slice(0,req.prompt.lastIndexOf('\n{')+1)
 a.source=id+'.json'
 a.files=Object.fromEntries(['original','bound','inputSchema','request','schema','prompt','raw','returned','result'].filter(k=>a[k]).map(k=>[k,{size:Buffer.byteLength(a[k]),hash:createHash('sha256').update(a[k]).digest('hex')}]))
 list.push(a)
}
const src={}
for(const name of ['default.nix','catalogue.nix','cli.nix','profile.nix','setup.nix','assignments','render.nix'])src[name]=get('ops-bench/assignments/'+name)
const installed=join(home,'.lyx/profiles/assignments-claude.nix')
src['assignments-claude.nix']=get(installed)
const data={list,src,installed,mtime:statSync(installed).mtime.toISOString(),built:new Date().toISOString(),root}
const payload=JSON.stringify(data).replaceAll('<','\\u003c')
const html=get(new URL('report.template',import.meta.url)).replace('DATA_GOES_HERE',()=>payload)
write(join(out,'Terminal assignments.html'),html,{mode:0o600,flag:'wx'})
console.log(list.map(a=>a.id+' '+(a.raw?'raw':a.output?'parsed':'pending')+' '+(a.observed?a.mode:'requested')).join('\n'))
