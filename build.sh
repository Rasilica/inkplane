#!/bin/sh
set -eu
cd "$(dirname "$0")"
# Keep local registry and checkout paths out of panic messages in the embedded WASM.
sep=$(printf '\037')
flags=${CARGO_ENCODED_RUSTFLAGS-$(printf '%s' "${RUSTFLAGS-}" | tr ' ' '\037')}
export CARGO_ENCODED_RUSTFLAGS="${flags:+$flags$sep}--remap-path-prefix=$PWD=.$sep--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo"
cargo build --locked --release --target wasm32-unknown-unknown
node --input-type=module <<'JS'
import {readFileSync,writeFileSync} from 'node:fs'
const read=name=>readFileSync('web/'+name,'utf8')
const wasm=readFileSync('target/wasm32-unknown-unknown/release/inkplane.wasm').toString('base64')
const translations=JSON.parse(read('en.json'))
const js=['locale.js','templates.js','editor.js','canvas.js','design.js','reuse.js','library.js','svg.js','backup.js','player.js','plugin-sdk.js','wasm-plugin.js','parallel.js','connect.js','actions.js'].map(read).join('\n').replace(/'([^'\n]*[가-힣][^'\n]*)'/g,(literal,key)=>{
 if(!translations[key])throw Error('Missing translation: '+key)
 return 'translate('+literal+')'
}).replace('LANGUAGE_DATA',()=>JSON.stringify(translations)).replace('WASM_DATA',wasm)
const html=read('index.html').replace('/*STYLE*/',()=>read('style.css')).replace('/*APP*/',()=>js)
writeFileSync('target/Inkplane.html',html)
JS
