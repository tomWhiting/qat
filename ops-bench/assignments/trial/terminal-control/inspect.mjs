// Render an offline review from exported records. No session access or dispatch.
import {readFileSync, writeFileSync, readdirSync, existsSync} from 'node:fs'
import {join,basename} from 'node:path'

const [input,output]=process.argv.slice(2)
if(!input||!output)throw Error('Usage: node inspect.mjs HANDOFF_DIRECTORY_OR_STUDY.json OUTPUT.html')
const read=file=>readFileSync(file,'utf8')
function loadDirectory(root){
  const list=[],src={}
  const entries=readdirSync(root,{withFileTypes:true}).sort((a,b)=>a.name.localeCompare(b.name))
  for(const entry of entries){
    const path=join(root,entry.name)
    if(entry.isFile()&&(/\.nix$|\.rs · /.test(entry.name)||entry.name==='assignments')){
      src[entry.name]=read(path)
    }
    if(!entry.isDirectory()||!existsSync(join(path,'01 input.json')))continue
    const file=name=>read(join(path,name))
    const receipt=file('07 runtime receipt.json')
    const name=basename(entry.name)
    list.push({
      id:JSON.parse(receipt).assignment_id+'-'+list.length,
      title:name.replace(/^\d+ /,''),source:name+'/01 input.json',
      original:file('01 input.json'),inputSchema:file('02 input.schema.json'),
      bound:file('03 bound.json'),schema:file('04 output.schema.json'),
      request:file('05 request.json'),prompt:file('06 prompt.txt'),observed:true,
      receipt,argv:JSON.parse(file('08 reconstructed arguments.json')),
      raw:file('09 final tool input.json'),returned:file('10 Lyx stdout.json'),
      result:file('11 result.json'),user:file('12 recorded user message.json'),
      block:file('13 tool block formatted.json'),stages:JSON.parse(file('14 attempts.json'))
    })
  }
  return {list,src}
}
const data=input.endsWith('.json')?JSON.parse(read(input)):loadDirectory(input)
if(!data.list.length)throw Error('No exported runs found')
const template=read(new URL('walk.template',import.meta.url))
const page=template.replace('DATA_GOES_HERE',()=>JSON.stringify(data).replaceAll('<','\\u003c'))
writeFileSync(output,page,{mode:0o600,flag:'wx'})
