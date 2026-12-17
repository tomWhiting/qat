#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo build --offline --locked --target wasm32-unknown-unknown --release
node --input-type=module <<'JS'
import {readFileSync as read, writeFileSync as write} from 'node:fs'
const wasm = read('target/wasm32-unknown-unknown/release/within_sheet.wasm')
const page = read('sheet.html','utf8')
  .replace('WASM_BYTES',wasm.toString('base64'))
  .replace('DOCUMENT_BYTES',read('../../../README.md','base64'))
write('target/within.html',page)
console.log('target/within.html', Buffer.byteLength(page),'bytes including', wasm.length,'bytes of Wasm')
JS
