// Package only the read-only module. A stale or incorrectly built editor must fail the build.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { gzipSync } from 'node:zlib'

const path = name => new URL(name, import.meta.url)
const text = name => readFileSync(path(name), 'utf8').replaceAll('\r\n', '\n')
const hash = source => createHash('sha256').update(source).digest('base64')
const binary = readFileSync(path('../../engine/target/inkplane-viewer.wasm'))
const wasm = new WebAssembly.Module(binary)
assert.deepEqual(WebAssembly.Module.imports(wasm), [{ module: 'host', name: 'read', kind: 'function' }])
assert.deepEqual(WebAssembly.Module.exports(wasm).filter(e => e.kind === 'function').map(e => e.name).sort(),
  ['draw', 'open', 'out', 'out_len', 'page'])
const html = text('index.html')
const script = text('controls.mjs') + '\n' + text('view.js')
const worker = text('worker.js')
assert.doesNotMatch(script + worker, /<\/script/i)
const parts = {
  notices: text('../../engine/THIRD-PARTY.txt').replaceAll('&', '&amp;').replaceAll('<', '&lt;'),
  wasm: gzipSync(binary, { level: 9 }).toString('base64'),
  worker, script,
  'script-hash': hash(script),
  'style-hash': hash(html.match(/<style>([\s\S]+)<\/style>/)[1]),
}
const bundle = html.replace(/@([a-z-]+)@/g, (_, key) => {
  assert.ok(Object.hasOwn(parts, key))
  return parts[key]
})
writeFileSync(path('../../engine/target/Inkplane-viewer.html'), bundle)
console.log('Inkplane-viewer.html', Buffer.byteLength(bundle), 'bytes')
