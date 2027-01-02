// Run after sh window.sh and sh web/view/build.sh.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { engine } from '../test/engine.mjs'

const root = new URL('../../', import.meta.url)
const viewer = new WebAssembly.Module(readFileSync(new URL('engine/target/inkplane-viewer.wasm', root)))

test('the viewer can only read a file and present its pages', () => {
  assert.deepEqual(WebAssembly.Module.imports(viewer), [{ module: 'host', name: 'read', kind: 'function' }])
  assert.deepEqual(WebAssembly.Module.exports(viewer).filter(e => e.kind === 'function').map(e => e.name).sort(),
    ['draw', 'open', 'out', 'out_len', 'page'])
})

function windowless() {
  let file
  const wasm = new WebAssembly.Instance(viewer, { host: {
    read(index, offset, at, length) {
      if (index || offset < 0 || offset + length > file.length) return 0
      new Uint8Array(wasm.memory.buffer, at >>> 0, length).set(file.subarray(offset, offset + length))
      return 1
    },
  } }).exports
  const bytes = () => new Uint8Array(wasm.memory.buffer, wasm.out() >>> 0, wasm.out_len()).slice()
  const json = () => JSON.parse(new TextDecoder().decode(bytes()))
  return {
    wasm,
    open(input) {
      const before = file
      file = input
      if (wasm.open(input.length)) return json()
      file = before
      return null
    },
    page: index => wasm.page(index) ? json() : null,
    draw: (...args) => wasm.draw(...args) ? bytes() : null,
  }
}

test('Korean text and both pages render byte for byte like the editor', async () => {
  const e = await engine()
  e.ask('create_node', { type: 'TEXT', characters: '화면을 공유해요', x: 20, y: 24, fontSize: 20 })
  const second = e.ask('create_page', { name: '두 번째' }).id
  e.ask('set_page', { id: second })
  e.ask('create_node', { type: 'RECTANGLE', x: -24, y: 8, width: 64, height: 48, fills: '#5A35E0' })
  const file = e.save(), v = windowless()
  assert.deepEqual(v.open(file), { pages: ['Page 1', '두 번째'], wide: false })
  e.open(file)
  const view = [1.5, -30, -10, 330, 128]
  assert.ok(v.page(0)[2] > 70)
  const first = v.draw(...view)
  assert.deepEqual(first, e.call('draw', '', ...view))
  e.ask('set_page', { id: second })
  assert.deepEqual(v.page(1), [-24, 8, 64, 48])
  const next = v.draw(...view)
  assert.deepEqual(next, e.call('draw', '', ...view))
  assert.notDeepEqual(first, next)
  assert.equal(v.open(file.subarray(0, 12)), null)
  assert.equal(v.page(2), null)
  assert.equal(v.page(-1), null)
  assert.deepEqual(v.draw(...view), next)
  v.page(0)
  assert.deepEqual(v.draw(...view), first)
})

test('bad files, missing pages and unsafe viewports cannot leak the previous output', () => {
  const v = windowless()
  assert.equal(v.page(0), null)
  assert.equal(v.draw(1, 0, 0, 20, 20), null)
  for (const size of [NaN, -1, 0, 3.4, 2 ** 53, Infinity]) assert.equal(v.wasm.open(size), 0)
  assert.ok(v.open(readFileSync(new URL('engine/tests/data/card.fig', root))).pages.length)
  assert.equal(v.draw(1, 0, 0, 8, 8).length, 256)
  for (const args of [[0, 0, 0, 1, 1], [NaN, 0, 0, 1, 1], [1, Infinity, 0, 1, 1], [1, 0, -Infinity, 1, 1],
    [1, 0, 0, 0, 4], [1, 0, 0, 4097, 1], [1, 0, 0, 1, 4097], [1, 0, 0, 3000, 3000]]) {
    assert.equal(v.draw(...args), null)
    assert.equal(v.wasm.out_len(), 0)
  }
})
