// Execute the pinned SDK with fake credentials and a fetch interception.
// The test launches Node with filesystem reads restricted and networking denied.
const fs = require("node:fs");
const {EventEmitter} = require("node:events");
const ts = require("../.inputs/package/lib/typescript.js");
require.extensions[".ts"] = (file, path) => {
  const {outputText} = ts.transpileModule(fs.readFileSync(path, "utf8"), {
    fileName: path,
    compilerOptions: {module: ts.ModuleKind.CommonJS, target:ts.ScriptTarget.ES2022, esModuleInterop:true},
  });
  file._compile(outputText, path);
};
require.extensions[".cts"] = require.extensions[".ts"];
const root="../.inputs/openai-node-37f3d4cea93d6fa172fabef3eda09f047eb298c1/src";
const {OpenAI}=require(root+"/client.ts");
const requests=[];
let respond;
const client=new OpenAI({
  apiKey:"fixture", baseURL:"https://example.test/v1",maxRetries:0,
  fetch:async (url,init)=>{
    const headers=new Headers(init.headers);
    const fields=["authorization","content-type","accept","openai-beta"];
    requests.push({reply:respond,method:init.method,url:String(url),headers:Object.fromEntries(fields.map(h=>[h,headers.get(h)])),body:init.body??null});
    return new Response(respond.body,{status:respond.status,headers:{"content-type":respond.type,"x-request-id":"req_1"}});
  },
});
async function main(){
 const output={requests,results:[]};
 function record(value) {
   const raw=JSON.parse(respond.body);
   const fields=Object.keys(raw).filter(k=>Object.hasOwn(value,k));
   if(!fields.length)throw Error("no observable response fields");
   output.results.push(Object.fromEntries(fields.map(k=>[k,value[k]])));
 }
 const response={id:"resp_1",object:"response",output:[{type:"message",content:[{type:"output_text",text:"yes"}]}],usage:{input_tokens_details:{cached_tokens:17}}};
 const json=(v,status=200)=>({body:JSON.stringify(v),type:"application/json",status});
 const id="a/b?#@:+!$&'()*;,=ä";
 const include=["file_search_call.results","reasoning.encrypted_content"];
 for (const [api,opts] of [[client.responses,{}],[client.beta.responses,{betas:["responses_multi_agent=v1"]}]]){
   respond=json(response);
   const got=await api.create({...opts,model:"m",input:"hello",store:false});
   record(got);
   if(api===client.responses) output.text=got.output_text;
   output.usage=got.usage;
   record(await api.retrieve(id,{...opts,include,stream:false,starting_after:3,include_obfuscation:false}));
   respond=json({id:"r",object:"response.deleted",deleted:true});
   record(await api.delete("r",opts));
   respond=json(response);
   record(await api.cancel("r",opts));
   respond=json({object:"list",data:[],first_id:null,last_id:null,has_more:false});
   record(await api.inputItems.list("r",{...opts,limit:2,order:"asc",after:"x+y &",include}));
   respond=json({object:"response.input_tokens",input_tokens:3});
   record(await api.inputTokens.count({...opts,input:"hi"}));
   respond=json({object:"response.compaction",id:"c",output:[]});
   record(await api.compact({...opts,model:"m"}));
 }
 const delta={type:"response.output_text.delta",delta:"✅",sequence_number:0};
 const terminal={type:"response.completed",response,sequence_number:1};
 respond={body:[delta,terminal].map(event=>"event: "+event.type+"\ndata: "+JSON.stringify(event)+"\n\n").join(""),type:"text/event-stream",status:200};
 output.events=[];
 for await(const ev of await client.responses.create({model:"m",input:"stream",stream:true}))output.events.push(ev);
 respond=json({error:{type:"rate_limit",message:"slow down"}},429);
 try{await client.responses.cancel("failed");}catch(e){output.error={status:e.status,requestID:e.requestID,body:e.error};}
 // Compare every success status against the SDK. Fetch forbids bodies
 // for 204 and 205. Also exercise an empty JSON body without Content-Length.
 output.statuses=[];
 for (let status=200;status<=300;status++){
    respond=status===204||status===205?{body:null,status,type:"application/json"}:json({id:"r",deleted:true,object:"response.deleted"},status);
    if(status===300)respond={body:"",status:200,type:"application/json"};
    const result=await client.responses.delete("r");
    output.statuses.push({status:respond.status,empty:result==null});
 }
 output.sockets=[];
 for(const prefix of ["","beta/"]){
    const {ResponsesWSBase}=require(root+"/resources/"+prefix+"responses/ws-base.ts");
    const capture={sent:[],received:[],raw:[]};
    class Reference extends ResponsesWSBase{
      _createSocket(url,headers){
        capture.url=url.href;
        capture.authorization=headers.Authorization;
        return Object.assign(new EventEmitter(),{readyState:1,send:s=>capture.sent.push(s),close(){}});
      }
    }
    const ws=new Reference(client);
    ws.on("event",ev=>capture.received.push(ev));
    ws.on("raw",bytes=>capture.raw.push(Array.from(bytes)));
    ws._connectInitial();
    ws.socket.emit("open");
    ws.send({model:"m",input:"hello",stream_id:"a",type:"response.create"});
    if(prefix)ws.send({response_id:"r",input:[{role:"user",content:"hi"}],type:"response.inject"});
    ws.send({previous_response_id:"r",input:"more",type:"response.steer"});
    ws.send({buffer_id:"b",content:{type:"input_audio",format:{type:"audio/wav"}},type:"content_part_buffer.create"});
    ws.send({buffer_id:"b",data:"AA==",type:"content_part_buffer.append"});
    ws.send({buffer_id:"b",type:"content_part_buffer.delete"});
    ws.socket.emit("message",Buffer.from(JSON.stringify(terminal)),true);
    for(const event of [delta,terminal])ws.socket.emit("message",JSON.stringify(event),false);
    ws.close();
    output.sockets.push(capture);
 }
 process.stdout.write(JSON.stringify(output));
}
main().catch(e=>{console.error(e);process.exitCode=1});
