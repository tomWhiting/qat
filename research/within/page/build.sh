#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo build --release --locked --offline --target wasm32-unknown-unknown
node --input-type=module <<'JS'
import {readFileSync as read, writeFileSync as write} from 'node:fs'
const module = read('target/wasm32-unknown-unknown/release/within_page.wasm')
const page = read('index.html','utf8')
  .replace('/*STYLE*/',()=>read('within.css','utf8'))
  .replace('/*HOST*/',()=>read('host.js','utf8')+'\n'+read('gpu.js','utf8'))
  .replace('WASM_BYTES',module.toString('base64'))
  .replace('DOCUMENT_BYTES',read('ferry.txt','base64'))
write('target/within.html',page)
console.log('target/within.html', Buffer.byteLength(page),'bytes including', module.length,'bytes of Wasm')
JS
