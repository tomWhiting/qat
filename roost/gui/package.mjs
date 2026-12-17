// Package the same modules for a host with no HTTP server or imports from disk.
import {readFileSync,writeFileSync} from 'node:fs'
process.chdir(process.argv[2])
function data(mime,bytes){return 'data:'+mime+';base64,'+Buffer.from(bytes).toString('base64')}
function bundle(name){
  const code=readFileSync(name,'utf8').replace(/from '(\.\/\w+\.mjs)'/g,(_,child)=>"from '"+bundle(child)+"'")
  return data('text/javascript',code)
}
const script=`import {surface,lexer} from '${bundle('surface.mjs')}'
const send=(type,detail)=>window.webkit?.messageHandlers?.roost?.postMessage({type,detail})
const mount=document.querySelector('main')
const highlight=await lexer('${data("application/wasm",readFileSync("lexer.wasm"))}')
const view=surface(mount,{highlight,stylesheet:'${data("text/css",readFileSync("surface.css"))}'})
await view.ready
for(const type of ['roost-reference','roost-link','roost-drag'])mount.addEventListener(type,e=>send(type,e.detail))
window.roost=view
send("ready",{})
`
writeFileSync('embed.html',`<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline' 'wasm-unsafe-eval' data:; style-src 'unsafe-inline' data:; connect-src data:">
<style>html,body{margin:0}main{container-type:inline-size}</style><main></main>
<script type="module">${script}</script>`)
